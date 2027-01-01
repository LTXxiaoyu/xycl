use serde::{Deserialize, Serialize};
use xycl_game::world::World;

use crate::{LocalInventory, LocalSaveStack, LocalStack};

pub const ARMOR_STAND_WIDTH: f64 = 0.5;
pub const ARMOR_STAND_HEIGHT: f64 = 1.975;
pub const SLOT_MAINHAND: usize = 0;
pub const SLOT_OFFHAND: usize = 1;
pub const SLOT_FEET: usize = 2;
pub const SLOT_LEGS: usize = 3;
pub const SLOT_CHEST: usize = 4;
pub const SLOT_HEAD: usize = 5;
const FILTER_BITS: [u32; 6] = [0, 5, 1, 2, 3, 4];

#[derive(Clone, Debug)]
pub struct LocalArmorStand {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub small: bool,
    pub show_arms: bool,
    pub no_base_plate: bool,
    pub marker: bool,
    pub invisible: bool,
    pub disabled_slots: u32,
    pub equipment: [Option<LocalStack>; 6],
    pub last_hit: i64,
    pub velocity_y: f64,
    pub on_ground: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct LocalArmorStandSave {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    #[serde(default)]
    pub yaw: f32,
    #[serde(default)]
    pub small: bool,
    #[serde(default)]
    pub show_arms: bool,
    #[serde(default)]
    pub no_base_plate: bool,
    #[serde(default)]
    pub marker: bool,
    #[serde(default)]
    pub invisible: bool,
    #[serde(default)]
    pub disabled_slots: u32,
    #[serde(default)]
    pub equipment: Vec<LocalSaveStack>,
    #[serde(default)]
    pub velocity_y: f64,
    #[serde(default)]
    pub on_ground: bool,
}

#[derive(Clone, Debug)]
pub enum HitResult {
    Wobble,
    Broken { drop_stand: bool, equipment: Vec<LocalStack> },
    Ignored,
}

pub fn is_hand(slot: usize) -> bool {
    slot == SLOT_MAINHAND || slot == SLOT_OFFHAND
}

pub fn equipment_slot_for_item(item: Option<&str>) -> usize {
    let Some(item) = item else { return SLOT_MAINHAND; };
    match item {
        "minecraft:elytra" => return SLOT_CHEST,
        "minecraft:shield" => return SLOT_OFFHAND,
        "minecraft:carved_pumpkin" | "minecraft:skeleton_skull" | "minecraft:wither_skeleton_skull" | "minecraft:player_head" | "minecraft:zombie_head" | "minecraft:creeper_head" | "minecraft:dragon_head" | "minecraft:piglin_head" => return SLOT_HEAD,
        _ => {}
    }
    match crate::local_armor_stats(item) {
        Some((0, _, _)) => SLOT_HEAD,
        Some((1, _, _)) => SLOT_CHEST,
        Some((2, _, _)) => SLOT_LEGS,
        Some((3, _, _)) => SLOT_FEET,
        _ => SLOT_MAINHAND,
    }
}

pub fn placement_yaw(player_yaw: f32) -> f32 {
    let mut value = (player_yaw - 180.0) % 360.0;
    if value >= 180.0 {
        value -= 360.0;
    } else if value < -180.0 {
        value += 360.0;
    }
    ((value + 22.5) / 45.0).floor() * 45.0
}

pub fn dispenser_equip_slot(item: &str) -> Option<usize> {
    match item {
        "minecraft:elytra" => Some(SLOT_CHEST),
        "minecraft:shield" => Some(SLOT_OFFHAND),
        "minecraft:carved_pumpkin" | "minecraft:skeleton_skull" | "minecraft:player_head" | "minecraft:zombie_head" | "minecraft:creeper_head" | "minecraft:dragon_head" | "minecraft:piglin_head" => Some(SLOT_HEAD),
        _ => match crate::local_armor_stats(item) {
            Some((0, _, _)) => Some(SLOT_HEAD),
            Some((1, _, _)) => Some(SLOT_CHEST),
            Some((2, _, _)) => Some(SLOT_LEGS),
            Some((3, _, _)) => Some(SLOT_FEET),
            _ => None,
        },
    }
}

pub fn is_dispenser_equipment(item: &str) -> bool {
    if dispenser_equip_slot(item).is_some() { return true; }
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if short == "saddle" || short == "wolf_armor" { return true; }
    if let Some(prefix) = short.strip_suffix("_carpet") {
        return crate::loom::DYE_COLORS.contains(&prefix);
    }
    if let Some(prefix) = short.strip_suffix("_harness") {
        return crate::loom::DYE_COLORS.contains(&prefix);
    }
    if let Some(prefix) = short.strip_suffix("_horse_armor") {
        return matches!(prefix, "leather" | "copper" | "iron" | "golden" | "diamond" | "netherite");
    }
    false
}

pub fn equip_sound(item: &str) -> Option<&'static str> {
    if item == "minecraft:elytra" { return Some("minecraft:item.armor.equip_elytra"); }
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    if short.starts_with("leather_") { Some("minecraft:item.armor.equip_leather") }
    else if short.starts_with("copper_") { Some("minecraft:item.armor.equip_copper") }
    else if short.starts_with("chainmail_") { Some("minecraft:item.armor.equip_chain") }
    else if short.starts_with("iron_") { Some("minecraft:item.armor.equip_iron") }
    else if short.starts_with("golden_") { Some("minecraft:item.armor.equip_gold") }
    else if short.starts_with("diamond_") { Some("minecraft:item.armor.equip_diamond") }
    else if short.starts_with("netherite_") { Some("minecraft:item.armor.equip_netherite") }
    else if short == "turtle_helmet" { Some("minecraft:item.armor.equip_turtle") }
    else if short.ends_with("_horse_armor") { Some("minecraft:entity.horse.armor") }
    else if short.ends_with("_harness") { Some("minecraft:entity.happy_ghast.equip") }
    else { None }
}

pub fn aabb_overlaps(a_min: [f64; 3], a_max: [f64; 3], b_min: [f64; 3], b_max: [f64; 3]) -> bool {
    a_min[0] < b_max[0] && a_max[0] > b_min[0] && a_min[1] < b_max[1] && a_max[1] > b_min[1] && a_min[2] < b_max[2] && a_max[2] > b_min[2]
}

fn solid_state(world: &World, solid_states: &[bool], x: i32, y: i32, z: i32) -> bool {
    let state = world.block_state(x, y, z);
    state != 0 && *solid_states.get(state as usize).unwrap_or(&true)
}

fn aabb_solid(world: &World, solid_states: &[bool], min: [f64; 3], max: [f64; 3]) -> bool {
    let x0 = (min[0] + 0.001).floor() as i32;
    let x1 = (max[0] - 0.001).floor() as i32;
    let y0 = (min[1] + 0.001).floor() as i32;
    let y1 = (max[1] - 0.001).floor() as i32;
    let z0 = (min[2] + 0.001).floor() as i32;
    let z1 = (max[2] - 0.001).floor() as i32;
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                if solid_state(world, solid_states, x, y, z) { return true; }
            }
        }
    }
    false
}

impl LocalArmorStand {
    pub fn new(x: f64, y: f64, z: f64, yaw: f32) -> Self {
        Self {
            x, y, z, yaw, small: false, show_arms: false, no_base_plate: false, marker: false, invisible: false,
            disabled_slots: 0, equipment: std::array::from_fn(|_| None), last_hit: -1000, velocity_y: 0.0, on_ground: false,
        }
    }

    pub fn from_save(save: &LocalArmorStandSave, state_of: &dyn Fn(&str) -> u32) -> Option<Self> {
        if !(save.x.is_finite() && save.y.is_finite() && save.z.is_finite() && save.yaw.is_finite() && save.velocity_y.is_finite()) { return None; }
        let mut stand = Self::new(save.x, save.y, save.z, save.yaw);
        stand.small = save.small;
        stand.show_arms = save.show_arms;
        stand.no_base_plate = save.no_base_plate;
        stand.marker = save.marker;
        stand.invisible = save.invisible;
        stand.disabled_slots = save.disabled_slots;
        stand.velocity_y = save.velocity_y;
        stand.on_ground = save.on_ground;
        for item in &save.equipment {
            if !(0..6).contains(&item.slot) || item.count <= 0 || item.item.is_empty() { continue; }
            stand.equipment[item.slot as usize] = Some(LocalStack {
                item: item.item.clone(), state: state_of(&item.item), count: item.count.clamp(1, i32::MAX as i64) as i32,
                damage: item.damage.clamp(0, i32::MAX as i64) as i32, components: item.components.clone(),
            });
        }
        Some(stand)
    }

    pub fn to_save(&self) -> LocalArmorStandSave {
        let mut equipment = Vec::new();
        for (slot, item) in self.equipment.iter().enumerate() {
            if let Some(stack) = item {
                if stack.count > 0 && !stack.item.is_empty() {
                    equipment.push(LocalSaveStack {
                        slot: slot as i64, item: stack.item.clone(), state: stack.state as i64, count: stack.count as i64,
                        damage: stack.damage as i64, components: stack.components.clone(), ..Default::default()
                    });
                }
            }
        }
        LocalArmorStandSave {
            x: self.x, y: self.y, z: self.z, yaw: self.yaw, small: self.small, show_arms: self.show_arms,
            no_base_plate: self.no_base_plate, marker: self.marker, invisible: self.invisible,
            disabled_slots: self.disabled_slots, equipment, velocity_y: self.velocity_y, on_ground: self.on_ground,
        }
    }

    pub fn scale(&self) -> f64 {
        if self.small { 0.5 } else { 1.0 }
    }

    pub fn width(&self) -> f64 {
        if self.marker { 0.0 } else { ARMOR_STAND_WIDTH * self.scale() }
    }

    pub fn height(&self) -> f64 {
        if self.marker { 0.0 } else { ARMOR_STAND_HEIGHT * self.scale() }
    }

    pub fn aabb_min(&self) -> [f64; 3] {
        let half = self.width() / 2.0;
        [self.x - half, self.y, self.z - half]
    }

    pub fn aabb_max(&self) -> [f64; 3] {
        let half = self.width() / 2.0;
        [self.x + half, self.y + self.height(), self.z + half]
    }

    pub fn has_item(&self, slot: usize) -> bool {
        self.equipment.get(slot).and_then(|s| s.as_ref()).map_or(false, |s| s.count > 0)
    }

    pub fn is_disabled(&self, slot: usize) -> bool {
        if slot >= 6 { return true; }
        (self.disabled_slots & (1 << FILTER_BITS[slot])) != 0 || (is_hand(slot) && !self.show_arms)
    }

    pub fn clicked_slot(&self, hit_point: [f64; 3]) -> usize {
        let click_y = (hit_point[1] - self.y) / (self.scale() * 1.0);
        let small = self.small;
        if click_y >= 0.1 && click_y < 0.1 + if small { 0.8 } else { 0.45 } && self.has_item(SLOT_FEET) {
            return SLOT_FEET;
        }
        let chest_start = 0.9 + if small { 0.3 } else { 0.0 };
        if click_y >= chest_start && click_y < 0.9 + if small { 1.0 } else { 0.7 } && self.has_item(SLOT_CHEST) {
            return SLOT_CHEST;
        }
        if click_y >= 0.4 && click_y < 0.4 + if small { 1.0 } else { 0.8 } && self.has_item(SLOT_LEGS) {
            return SLOT_LEGS;
        }
        if click_y >= 1.6 && self.has_item(SLOT_HEAD) {
            return SLOT_HEAD;
        }
        if self.has_item(SLOT_MAINHAND) {
            return SLOT_MAINHAND;
        }
        if !self.has_item(SLOT_OFFHAND) {
            return SLOT_MAINHAND;
        }
        SLOT_OFFHAND
    }

    pub fn swap_item(&mut self, inventory: &mut LocalInventory, hotbar: i32, slot: usize, creative: bool) -> bool {
        if slot >= 6 { return false; }
        let hand_index = 36 + hotbar.clamp(0, 8) as usize;
        let has_stand = self.has_item(slot);
        let hand_count = inventory.slots.get(hand_index).and_then(|s| s.as_ref()).map_or(0, |s| s.count);
        if has_stand && (self.disabled_slots & (1 << (FILTER_BITS[slot] + 8))) != 0 { return false; }
        if !has_stand && (self.disabled_slots & (1 << (FILTER_BITS[slot] + 16))) != 0 { return false; }
        if creative && !has_stand && hand_count > 0 {
            let mut one = inventory.slots[hand_index].clone().unwrap();
            one.count = 1;
            self.equipment[slot] = Some(one);
            return true;
        }
        if hand_count > 1 {
            if has_stand { return false; }
            let mut one = inventory.slots[hand_index].clone().unwrap();
            one.count = 1;
            self.equipment[slot] = Some(one);
            if let Some(stack) = inventory.slots[hand_index].as_mut() {
                stack.count -= 1;
            }
            return true;
        }
        let old = self.equipment[slot].take();
        let hand = inventory.slots[hand_index].take();
        self.equipment[slot] = hand;
        inventory.slots[hand_index] = old;
        true
    }

    pub fn interact(&mut self, inventory: &mut LocalInventory, hotbar: i32, hit_point: [f64; 3], creative: bool) -> bool {
        let held = inventory.held(hotbar).cloned();
        if self.marker || held.as_ref().map_or(false, |s| s.item == "minecraft:name_tag") {
            return false;
        }
        let held_slot = equipment_slot_for_item(held.as_ref().map(|s| s.item.as_str()));
        if held.is_none() {
            let clicked = self.clicked_slot(hit_point);
            let target = if self.is_disabled(clicked) { SLOT_MAINHAND } else { clicked };
            return self.has_item(target) && self.swap_item(inventory, hotbar, target, creative);
        }
        if self.is_disabled(held_slot) { return false; }
        if is_hand(held_slot) && !self.show_arms { return false; }
        self.swap_item(inventory, hotbar, held_slot, creative)
    }

    pub fn hit(&mut self, creative: bool, now: i64) -> HitResult {
        if self.marker || self.invisible { return HitResult::Ignored; }
        if creative {
            for slot in self.equipment.iter_mut() { *slot = None; }
            return HitResult::Broken { drop_stand: false, equipment: Vec::new() };
        }
        if now - self.last_hit <= 5 {
            let mut equipment = Vec::new();
            for slot in self.equipment.iter_mut() {
                if let Some(stack) = slot.take() { equipment.push(stack); }
            }
            self.last_hit = -1000;
            HitResult::Broken { drop_stand: true, equipment }
        } else {
            self.last_hit = now;
            HitResult::Wobble
        }
    }

    pub fn dispenser_equip(&mut self, item: &LocalStack, slot: usize) -> bool {
        if dispenser_equip_slot(&item.item) != Some(slot) { return false; }
        if slot >= 6 || slot == SLOT_MAINHAND || self.is_disabled(slot) || self.has_item(slot) { return false; }
        let mut stack = item.clone();
        stack.count = 1;
        self.equipment[slot] = Some(stack);
        true
    }

    pub fn explode(&mut self) -> Vec<LocalStack> {
        let mut equipment = Vec::new();
        for slot in self.equipment.iter_mut() {
            if let Some(stack) = slot.take() { equipment.push(stack); }
        }
        self.last_hit = -1000;
        equipment
    }

    fn collides_at(&self, x: f64, y: f64, z: f64, world: &World, solid_states: &[bool]) -> bool {
        let half = self.width() / 2.0;
        aabb_solid(world, solid_states, [x - half, y, z - half], [x + half, y + self.height(), z + half])
    }

    pub fn tick(&mut self, dt: f64, world: &World, solid_states: &[bool]) {
        if self.marker { return; }
        let ticks = (dt.max(0.0) * 20.0).min(20.0);
        let mut remaining = ticks;
        while remaining > 0.0 {
            let step = remaining.min(1.0);
            remaining -= step;
            self.velocity_y = (self.velocity_y - 0.08 * step) * 0.98f64.powf(step);
            let ny = self.y + self.velocity_y * step;
            if self.velocity_y < 0.0 {
                if self.collides_at(self.x, ny, self.z, world, solid_states) {
                    let land = ny.floor() + 1.0;
                    if !self.collides_at(self.x, land, self.z, world, solid_states) {
                        self.y = land;
                        self.velocity_y = 0.0;
                        self.on_ground = true;
                    } else {
                        self.velocity_y = 0.0;
                        self.on_ground = true;
                    }
                } else {
                    self.y = ny;
                    self.on_ground = false;
                }
            } else if self.velocity_y > 0.0 {
                if self.collides_at(self.x, ny, self.z, world, solid_states) {
                    self.velocity_y = 0.0;
                } else {
                    self.y = ny;
                    self.on_ground = false;
                }
            } else if self.collides_at(self.x, ny, self.z, world, solid_states) {
                self.on_ground = true;
            } else {
                self.y = ny;
                self.on_ground = false;
            }
        }
    }
}

pub fn placement_free(world: &World, solid_states: &[bool], x: f64, y: f64, z: f64) -> bool {
    let half = ARMOR_STAND_WIDTH / 2.0;
    let min = [x - half + 0.001, y, z - half + 0.001];
    let max = [x + half - 0.001, y + ARMOR_STAND_HEIGHT - 0.001, z + half - 0.001];
    !aabb_solid(world, solid_states, min, max)
}

pub fn raycast(stands: &[LocalArmorStand], origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> Option<(usize, [f64; 3])> {
    let mut best: Option<(usize, f64)> = None;
    for (i, stand) in stands.iter().enumerate() {
        if stand.marker || stand.invisible { continue; }
        let min = stand.aabb_min();
        let max = stand.aabb_max();
        let mut tmin = 0.0f64;
        let mut tmax = max_dist;
        let mut hit = true;
        for axis in 0..3 {
            if dir[axis].abs() < 1e-12 {
                if origin[axis] < min[axis] || origin[axis] > max[axis] { hit = false; break; }
            } else {
                let inv = 1.0 / dir[axis];
                let mut t1 = (min[axis] - origin[axis]) * inv;
                let mut t2 = (max[axis] - origin[axis]) * inv;
                if t1 > t2 { std::mem::swap(&mut t1, &mut t2); }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax { hit = false; break; }
            }
        }
        if !hit || tmax < 0.0 { continue; }
        let t = tmin.max(0.0);
        if best.map_or(true, |(_, bt)| t < bt) { best = Some((i, t)); }
    }
    best.map(|(i, t)| (i, [origin[0] + dir[0] * t, origin[1] + dir[1] * t, origin[2] + dir[2] * t]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::world::{Chunk, ChunkSection, PalettedContainer, World};
    use xycl_render::blockstate::BlockStateTable;

    fn test_table() -> &'static BlockStateTable { BlockStateTable::load() }

    fn test_world() -> (World, Vec<bool>) {
        let table = test_table();
        let mut world = World::default();
        let mut solid = vec![false; table.len()];
        let stone = table.find_state("minecraft:stone", &[]).unwrap();
        solid[stone as usize] = true;
        let sections = (0..24).map(|_| ChunkSection {
            non_empty_blocks: 0, fluid_count: 0,
            states: PalettedContainer::from_values(&[0; 4096]),
            biomes: PalettedContainer::from_values(&[0]),
        }).collect();
        world.insert_chunk(Chunk {
            x: 0, z: 0, heightmaps: Default::default(), sections,
            block_entities: Vec::new(), light: None,
            sky_light: vec![None; 24], block_light: vec![None; 24],
        });
        for x in -8..=8 {
            for z in -8..=8 {
                world.set_block_state(x, 60, z, stone);
            }
        }
        (world, solid)
    }

    fn stack(item: &str) -> LocalStack {
        LocalStack { item: item.to_string(), state: 0, count: 1, damage: 0, components: Default::default() }
    }

    #[test]
    fn armor_stand_items_choose_26_4_equipment_slots() {
        assert_eq!(equipment_slot_for_item(Some("minecraft:diamond_helmet")), SLOT_HEAD);
        assert_eq!(equipment_slot_for_item(Some("minecraft:diamond_chestplate")), SLOT_CHEST);
        assert_eq!(equipment_slot_for_item(Some("minecraft:diamond_leggings")), SLOT_LEGS);
        assert_eq!(equipment_slot_for_item(Some("minecraft:diamond_boots")), SLOT_FEET);
        assert_eq!(equipment_slot_for_item(Some("minecraft:elytra")), SLOT_CHEST);
        assert_eq!(equipment_slot_for_item(Some("minecraft:shield")), SLOT_OFFHAND);
        assert_eq!(equipment_slot_for_item(Some("minecraft:carved_pumpkin")), SLOT_HEAD);
        assert_eq!(equipment_slot_for_item(Some("minecraft:dragon_head")), SLOT_HEAD);
        assert_eq!(equipment_slot_for_item(Some("minecraft:diamond_sword")), SLOT_MAINHAND);
        assert_eq!(equipment_slot_for_item(None), SLOT_MAINHAND);
    }

    #[test]
    fn armor_stand_clicked_slot_follows_vertical_regions_and_small_scale() {
        let mut stand = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        for slot in 0..6 { stand.equipment[slot] = Some(stack("minecraft:stick")); }
        assert_eq!(stand.clicked_slot([0.0, 61.2, 0.0]), SLOT_FEET);
        assert_eq!(stand.clicked_slot([0.0, 61.8, 0.0]), SLOT_LEGS);
        assert_eq!(stand.clicked_slot([0.0, 62.0, 0.0]), SLOT_CHEST);
        assert_eq!(stand.clicked_slot([0.0, 62.8, 0.0]), SLOT_HEAD);
        assert_eq!(stand.clicked_slot([0.0, 61.05, 0.0]), SLOT_MAINHAND);
        stand.equipment[SLOT_MAINHAND] = None;
        assert_eq!(stand.clicked_slot([0.0, 61.05, 0.0]), SLOT_OFFHAND);
        stand.equipment[SLOT_OFFHAND] = None;
        assert_eq!(stand.clicked_slot([0.0, 61.05, 0.0]), SLOT_MAINHAND);
        stand.small = true;
        assert_eq!(stand.clicked_slot([0.0, 61.2, 0.0]), SLOT_FEET);
        assert_eq!(stand.clicked_slot([0.0, 61.5, 0.0]), SLOT_LEGS);
        assert_eq!(stand.clicked_slot([0.0, 61.65, 0.0]), SLOT_CHEST);
        stand.equipment[SLOT_CHEST] = None;
        stand.equipment[SLOT_LEGS] = None;
        assert_eq!(stand.clicked_slot([0.0, 61.85, 0.0]), SLOT_HEAD);
    }

    #[test]
    fn armor_stand_swaps_and_respects_disabled_flags() {
        let mut inv = LocalInventory::new(&[]);
        let mut stand = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        inv.slots[36] = Some(stack("minecraft:iron_chestplate"));
        assert!(stand.interact(&mut inv, 0, [0.0, 62.0, 0.0], false));
        assert_eq!(stand.equipment[SLOT_CHEST].as_ref().map(|s| s.item.as_str()), Some("minecraft:iron_chestplate"));
        assert!(inv.slots[36].is_none());
        assert!(stand.interact(&mut inv, 0, [0.0, 62.0, 0.0], false));
        assert!(stand.equipment[SLOT_CHEST].is_none());
        assert_eq!(inv.slots[36].as_ref().map(|s| s.item.as_str()), Some("minecraft:iron_chestplate"));
        inv.slots[36] = Some(stack("minecraft:diamond_sword"));
        assert!(!stand.interact(&mut inv, 0, [0.0, 61.2, 0.0], false));
        assert!(inv.slots[36].is_some());
        stand.show_arms = true;
        assert!(stand.interact(&mut inv, 0, [0.0, 61.2, 0.0], false));
        assert_eq!(stand.equipment[SLOT_MAINHAND].as_ref().map(|s| s.item.as_str()), Some("minecraft:diamond_sword"));
        stand.disabled_slots |= 1 << (FILTER_BITS[SLOT_MAINHAND] + 8);
        let mut inv2 = LocalInventory::new(&[]);
        inv2.slots[36] = Some(stack("minecraft:diamond_sword"));
        assert!(!stand.interact(&mut inv2, 0, [0.0, 61.2, 0.0], false));
        stand.disabled_slots = 0;
        let mut inv3 = LocalInventory::new(&[]);
        inv3.slots[36] = Some(LocalStack { count: 5, ..stack("minecraft:oak_planks") });
        let mut empty = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        empty.show_arms = true;
        assert!(empty.interact(&mut inv3, 0, [0.0, 61.2, 0.0], false));
        assert_eq!(empty.equipment[SLOT_MAINHAND].as_ref().map(|s| s.count), Some(1));
        assert_eq!(inv3.slots[36].as_ref().map(|s| s.count), Some(4));
        let mut inv4 = LocalInventory::new(&[]);
        inv4.slots[36] = Some(LocalStack { count: 10, ..stack("minecraft:diamond") });
        let mut creative_stand = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        creative_stand.show_arms = true;
        assert!(creative_stand.interact(&mut inv4, 0, [0.0, 61.2, 0.0], true));
        assert_eq!(creative_stand.equipment[SLOT_MAINHAND].as_ref().map(|s| s.count), Some(1));
        assert_eq!(inv4.slots[36].as_ref().map(|s| s.count), Some(10));
    }

    #[test]
    fn armor_stand_hit_wobbles_then_breaks_with_equipment() {
        let mut stand = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        stand.equipment[SLOT_HEAD] = Some(stack("minecraft:diamond_helmet"));
        stand.equipment[SLOT_MAINHAND] = Some(stack("minecraft:diamond_sword"));
        match stand.hit(false, 100) {
            HitResult::Wobble => {}
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(stand.last_hit, 100);
        match stand.hit(false, 105) {
            HitResult::Broken { drop_stand, equipment } => {
                assert!(drop_stand);
                assert_eq!(equipment.len(), 2);
                assert!(equipment.iter().any(|s| s.item == "minecraft:diamond_helmet"));
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(stand.equipment.iter().all(|s| s.is_none()));
        let mut creative_stand = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        creative_stand.equipment[SLOT_HEAD] = Some(stack("minecraft:diamond_helmet"));
        match creative_stand.hit(true, 100) {
            HitResult::Broken { drop_stand, equipment } => { assert!(!drop_stand); assert!(equipment.is_empty()); }
            other => panic!("unexpected {other:?}"),
        }
        assert!(creative_stand.equipment[SLOT_HEAD].is_none());
        let mut marker = LocalArmorStand::new(0.0, 61.0, 0.0, 0.0);
        marker.marker = true;
        assert!(matches!(marker.hit(true, 100), HitResult::Ignored));
    }

    #[test]
    fn armor_stand_gravity_settles_and_save_roundtrip() {
        let (world, solid) = test_world();
        let mut stand = LocalArmorStand::new(0.5, 70.0, 0.5, 45.0);
        stand.small = true;
        stand.show_arms = true;
        stand.disabled_slots = 0b1010;
        stand.equipment[SLOT_CHEST] = Some(stack("minecraft:iron_chestplate"));
        for _ in 0..200 { stand.tick(0.05, &world, &solid); }
        assert!((stand.y - 61.0).abs() < 1e-6, "y={}", stand.y);
        assert!(stand.on_ground);
        let save = stand.to_save();
        let restored = LocalArmorStand::from_save(&save, &|_| 0).unwrap();
        assert_eq!(restored.yaw, 45.0);
        assert!(restored.small && restored.show_arms);
        assert_eq!(restored.disabled_slots, 0b1010);
        assert_eq!(restored.equipment[SLOT_CHEST].as_ref().map(|s| s.item.as_str()), Some("minecraft:iron_chestplate"));
        let mut free = LocalArmorStand::new(0.5, 60.0, 0.5, 0.0);
        free.y = 61.0;
        assert!(placement_free(&world, &solid, 0.5, 61.0, 0.5));
        assert!(!placement_free(&world, &solid, 0.5, 59.5, 0.5));
    }

    #[test]
    fn armor_stand_placement_yaw_and_raycast() {
        assert_eq!(placement_yaw(0.0), -180.0);
        assert_eq!(placement_yaw(90.0), -90.0);
        assert_eq!(placement_yaw(180.0), 0.0);
        assert_eq!(placement_yaw(270.0), 90.0);
        assert_eq!(placement_yaw(44.0), -135.0);
        assert_eq!(placement_yaw(46.0), -135.0);
        let mut stands = vec![LocalArmorStand::new(0.5, 61.0, 0.5, 0.0)];
        let hit = raycast(&stands, [0.5, 62.0, -2.0], [0.0, 0.0, 1.0], 5.0).unwrap();
        assert_eq!(hit.0, 0);
        assert!((hit.1[2] - 0.25).abs() < 1e-6);
        assert!(raycast(&stands, [0.5, 62.0, -2.0], [0.0, 0.0, 1.0], 2.0).is_none());
        stands[0].invisible = true;
        assert!(raycast(&stands, [0.5, 62.0, -2.0], [0.0, 0.0, 1.0], 5.0).is_none());
    }

    #[test]
    fn armor_stand_dispenser_equipment_rules_follow_26_4() {
        assert_eq!(dispenser_equip_slot("minecraft:diamond_helmet"), Some(SLOT_HEAD));
        assert_eq!(dispenser_equip_slot("minecraft:copper_chestplate"), Some(SLOT_CHEST));
        assert_eq!(dispenser_equip_slot("minecraft:iron_leggings"), Some(SLOT_LEGS));
        assert_eq!(dispenser_equip_slot("minecraft:netherite_boots"), Some(SLOT_FEET));
        assert_eq!(dispenser_equip_slot("minecraft:turtle_helmet"), Some(SLOT_HEAD));
        assert_eq!(dispenser_equip_slot("minecraft:elytra"), Some(SLOT_CHEST));
        assert_eq!(dispenser_equip_slot("minecraft:shield"), Some(SLOT_OFFHAND));
        assert_eq!(dispenser_equip_slot("minecraft:carved_pumpkin"), Some(SLOT_HEAD));
        assert_eq!(dispenser_equip_slot("minecraft:skeleton_skull"), Some(SLOT_HEAD));
        assert_eq!(dispenser_equip_slot("minecraft:dragon_head"), Some(SLOT_HEAD));
        assert_eq!(dispenser_equip_slot("minecraft:wither_skeleton_skull"), None);
        assert_eq!(dispenser_equip_slot("minecraft:saddle"), None);
        assert_eq!(dispenser_equip_slot("minecraft:red_carpet"), None);
        assert_eq!(dispenser_equip_slot("minecraft:iron_horse_armor"), None);
        assert_eq!(dispenser_equip_slot("minecraft:stone"), None);
        assert_eq!(dispenser_equip_slot("minecraft:diamond_sword"), None);
        assert!(is_dispenser_equipment("minecraft:diamond_helmet"));
        assert!(is_dispenser_equipment("minecraft:saddle"));
        assert!(is_dispenser_equipment("minecraft:red_carpet"));
        assert!(is_dispenser_equipment("minecraft:black_harness"));
        assert!(is_dispenser_equipment("minecraft:iron_horse_armor"));
        assert!(is_dispenser_equipment("minecraft:wolf_armor"));
        assert!(is_dispenser_equipment("minecraft:shield"));
        assert!(is_dispenser_equipment("minecraft:carved_pumpkin"));
        assert!(is_dispenser_equipment("minecraft:piglin_head"));
        assert!(!is_dispenser_equipment("minecraft:wither_skeleton_skull"));
        assert!(!is_dispenser_equipment("minecraft:moss_carpet"));
        assert!(!is_dispenser_equipment("minecraft:pale_moss_carpet"));
        assert!(!is_dispenser_equipment("minecraft:stone"));
        assert!(!is_dispenser_equipment("minecraft:diamond_sword"));
        assert_eq!(equip_sound("minecraft:leather_chestplate"), Some("minecraft:item.armor.equip_leather"));
        assert_eq!(equip_sound("minecraft:copper_helmet"), Some("minecraft:item.armor.equip_copper"));
        assert_eq!(equip_sound("minecraft:chainmail_leggings"), Some("minecraft:item.armor.equip_chain"));
        assert_eq!(equip_sound("minecraft:iron_boots"), Some("minecraft:item.armor.equip_iron"));
        assert_eq!(equip_sound("minecraft:golden_helmet"), Some("minecraft:item.armor.equip_gold"));
        assert_eq!(equip_sound("minecraft:diamond_chestplate"), Some("minecraft:item.armor.equip_diamond"));
        assert_eq!(equip_sound("minecraft:netherite_leggings"), Some("minecraft:item.armor.equip_netherite"));
        assert_eq!(equip_sound("minecraft:turtle_helmet"), Some("minecraft:item.armor.equip_turtle"));
        assert_eq!(equip_sound("minecraft:elytra"), Some("minecraft:item.armor.equip_elytra"));
        assert_eq!(equip_sound("minecraft:shield"), None);
        assert_eq!(equip_sound("minecraft:carved_pumpkin"), None);
        assert_eq!(equip_sound("minecraft:dragon_head"), None);
        let mut stand = LocalArmorStand::new(0.5, 61.0, 0.5, 0.0);
        let mut chest = stack("minecraft:iron_chestplate");
        chest.count = 5;
        chest.components.name = Some("Armor".into());
        assert!(stand.dispenser_equip(&chest, SLOT_CHEST));
        assert_eq!(stand.equipment[SLOT_CHEST].as_ref().map(|s| s.count), Some(1));
        assert_eq!(stand.equipment[SLOT_CHEST].as_ref().and_then(|s| s.components.name.as_deref()), Some("Armor"));
        assert!(!stand.dispenser_equip(&chest, SLOT_CHEST));
        stand.equipment[SLOT_CHEST] = None;
        stand.disabled_slots |= 1 << FILTER_BITS[SLOT_CHEST];
        assert!(!stand.dispenser_equip(&chest, SLOT_CHEST));
        stand.disabled_slots = 0;
        assert!(!stand.dispenser_equip(&chest, SLOT_MAINHAND));
        assert!(!stand.dispenser_equip(&chest, SLOT_HEAD));
        assert!(stand.equipment[SLOT_HEAD].is_none());
        let mut helmet = stack("minecraft:diamond_helmet");
        helmet.count = 3;
        assert!(stand.dispenser_equip(&helmet, SLOT_HEAD));
        assert_eq!(stand.equipment[SLOT_HEAD].as_ref().map(|s| s.count), Some(1));
    }

    #[test]
    fn armor_stand_explosion_drops_equipment_without_stand_item() {
        let mut stand = LocalArmorStand::new(5.5, 70.25, 2.5, 30.0);
        let mut helmet = stack("minecraft:diamond_helmet");
        helmet.components.name = Some("Head".into());
        stand.equipment[SLOT_HEAD] = Some(helmet);
        let mut sword = stack("minecraft:diamond_sword");
        sword.count = 1;
        sword.damage = 17;
        stand.equipment[SLOT_MAINHAND] = Some(sword);
        let mut equipment = stand.explode();
        assert_eq!(equipment.len(), 2);
        assert!(equipment.iter().all(|s| s.item != "minecraft:armor_stand"));
        let head = equipment.iter().find(|s| s.item == "minecraft:diamond_helmet").unwrap();
        assert_eq!(head.components.name.as_deref(), Some("Head"));
        let sword = equipment.iter().find(|s| s.item == "minecraft:diamond_sword").unwrap();
        assert_eq!(sword.damage, 17);
        assert!(stand.equipment.iter().all(|s| s.is_none()));
        assert_eq!(stand.last_hit, -1000);
        let mut empty = LocalArmorStand::new(5.5, 70.0, 2.5, 0.0);
        assert!(empty.explode().is_empty());
    }
}
