//! Single-player chiseled bookshelves (26.4 `ChiseledBookShelfBlock`).
//!
//! A bookshelf holds six single books in a `2 x 3` grid, stores occupancy
//! in the block state (`slot_0_occupied` .. `slot_5_occupied`) and exposes
//! `last_interacted_slot + 1` to comparators. The item stacks and the last
//! interacted slot live in block-entity style side data owned by the engine.

use xycl_render::blockstate::BlockStateTable;

use crate::{LocalSaveStack, LocalStack};

/// `#minecraft:bookshelf_books` in 26.4.
pub const BOOK_ITEMS: [&str; 5] = [
    "minecraft:book",
    "minecraft:written_book",
    "minecraft:enchanted_book",
    "minecraft:writable_book",
    "minecraft:knowledge_book",
];

pub fn is_book(item: &str) -> bool {
    BOOK_ITEMS.contains(&item)
}

pub fn is_chiseled_bookshelf(name: &str) -> bool {
    name == "minecraft:chiseled_bookshelf"
}

/// `ChiseledBookShelfBlock.getStateForPlacement`: `FACING` is the opposite of
/// the player's horizontal look direction (engine yaw 0 looks south, so the
/// bookshelf faces north).
pub fn placement_state(table: &BlockStateTable, yaw_degrees: f32) -> Option<u32> {
    let rad = yaw_degrees.to_radians();
    let forward = [rad.sin(), -rad.cos()];
    let facing = if forward[0].abs() > forward[1].abs() {
        if forward[0] > 0.0 { "east" } else { "west" }
    } else if forward[1] > 0.0 {
        "south"
    } else {
        "north"
    };
    let empty = [("slot_0_occupied", "false"), ("slot_1_occupied", "false"),
        ("slot_2_occupied", "false"), ("slot_3_occupied", "false"),
        ("slot_4_occupied", "false"), ("slot_5_occupied", "false")];
    let mut props: Vec<(&str, &str)> = vec![("facing", facing)];
    props.extend_from_slice(&empty);
    table.find_state("minecraft:chiseled_bookshelf", &props)
}

fn slot_occupied(slot: &Option<LocalStack>) -> bool {
    slot.as_ref().map(|s| s.count > 0 && !s.item.is_empty()).unwrap_or(false)
}

/// Recompute the six `slot_N_occupied` block-state properties from the shelf
/// contents, keeping `facing` and any other properties.
pub fn occupied_state(table: &BlockStateTable, state: u32, slots: &[Option<LocalStack>]) -> Option<u32> {
    let keys: Vec<String> = (0..6).map(|i| format!("slot_{i}_occupied")).collect();
    let values: Vec<&str> = (0..6).map(|i| match slots.get(i) {
        Some(slot) if slot_occupied(slot) => "true",
        _ => "false",
    }).collect();
    let overrides: Vec<(&str, &str)> = keys.iter().zip(values).map(|(k, v)| (k.as_str(), v)).collect();
    table.state_with(state, &overrides)
}

fn section(coordinate: f64, sections: i32) -> i32 {
    let clamped = coordinate.clamp(0.0, 1.0);
    ((clamped * sections as f64).floor() as i32).clamp(0, sections - 1)
}

/// 26.4 `SelectableSlotContainer.getHitSlot`: the hit face must equal the
/// bookshelf `facing`, the point is mapped to local section coordinates and
/// the slot is `column + row * 3` (rows 2, columns 3).
pub fn hit_slot(table: &BlockStateTable, state: u32, pos: [i32; 3], hit: [f64; 3], face: i32) -> Option<usize> {
    let face_name = match face {
        0 => "down",
        1 => "up",
        2 => "north",
        3 => "south",
        4 => "west",
        5 => "east",
        _ => return None,
    };
    let key = table.variant_key(state);
    let props = xycl_render::blockstate::parse_props(key);
    let facing = *props.get("facing")?;
    if facing != face_name || matches!(face, 0 | 1) {
        return None;
    }
    let rx = (hit[0] - pos[0] as f64).clamp(0.0, 1.0);
    let ry = (hit[1] - pos[1] as f64).clamp(0.0, 1.0);
    let rz = (hit[2] - pos[2] as f64).clamp(0.0, 1.0);
    let (x, y) = match facing {
        "north" => (1.0 - rx, ry),
        "south" => (rx, ry),
        "west" => (rz, ry),
        "east" => (1.0 - rz, ry),
        _ => return None,
    };
    let row = section(1.0 - y, 2);
    let column = section(x, 3);
    Some((column + row * 3) as usize)
}

/// Sound events played by `addBook` / `removeBook` (`SoundSource.BLOCKS`).
pub fn sound_event(insert: bool, enchanted: bool) -> &'static str {
    match (insert, enchanted) {
        (true, true) => "minecraft:block.chiseled_bookshelf.insert_enchanted",
        (true, false) => "minecraft:block.chiseled_bookshelf.insert",
        (false, true) => "minecraft:block.chiseled_bookshelf.pickup_enchanted",
        (false, false) => "minecraft:block.chiseled_bookshelf.pickup",
    }
}

/// Block-entity state of one chiseled bookshelf.
#[derive(Clone, Debug)]
pub struct Shelf {
    pub slots: Vec<Option<LocalStack>>,
    pub last_interacted: i32,
}

impl Default for Shelf {
    fn default() -> Self {
        Self { slots: vec![None; 6], last_interacted: -1 }
    }
}

impl Shelf {
    pub fn new() -> Self { Self::default() }

    pub fn has_items(&self) -> bool {
        self.slots.iter().take(6).any(slot_occupied)
    }

    /// Comparator signal: `last_interacted_slot + 1` (0 when never interacted).
    pub fn analog_signal(&self) -> i32 {
        if self.last_interacted >= 0 { (self.last_interacted + 1).clamp(0, 15) } else { 0 }
    }

    /// Build shelf slots from saved stacks (`slot` 0..=5, no stack counts > 1).
    pub fn slots_from_save(stacks: &[LocalSaveStack]) -> Vec<Option<LocalStack>> {
        let mut slots: Vec<Option<LocalStack>> = vec![None; 6];
        for s in stacks {
            if (0..6).contains(&s.slot) && s.count > 0 && is_book(&s.item) {
                slots[s.slot as usize] = Some(LocalStack {
                    item: s.item.clone(), state: s.state as u32, count: 1,
                    damage: s.damage.clamp(0, i32::MAX as i64) as i32,
                    components: s.components.clone(), ..Default::default()
                });
            }
        }
        slots
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_facing_and_hit_slots_follow_26_4() {
        let table = BlockStateTable::load();
        let north = placement_state(&table, 0.0).unwrap();
        let key = table.variant_key(north);
        assert!(key.contains("facing=north"), "{key}");
        assert!(key.contains("slot_0_occupied=false"), "{key}");
        // 引擎 yaw 90 看向西（dir=-sin(yaw)），FACING 取反方向 east。
        let east = placement_state(&table, 90.0).unwrap();
        assert!(table.variant_key(east).contains("facing=east"), "{}", table.variant_key(east));
        // 面向北：点击北面，x 反向映射，y 从顶部向下分区。
        let pos = [10, 64, 20];
        let hit = [10.8, 64.75, 20.0];
        assert_eq!(hit_slot(&table, north, pos, hit, 2), Some(0));
        let hit = [10.8, 64.25, 20.0];
        assert_eq!(hit_slot(&table, north, pos, hit, 2), Some(3));
        let hit = [10.1, 64.75, 20.0];
        assert_eq!(hit_slot(&table, north, pos, hit, 2), Some(2));
        assert_eq!(hit_slot(&table, north, pos, [10.5, 65.0, 20.5], 1), None);
        assert_eq!(hit_slot(&table, north, pos, [10.5, 64.5, 20.0], 3), None);
    }

    #[test]
    fn occupied_state_and_comparator_signal_follow_contents() {
        let table = BlockStateTable::load();
        let state = placement_state(&table, 180.0).unwrap();
        let mut shelf = Shelf::new();
        assert_eq!(shelf.analog_signal(), 0);
        assert!(!shelf.has_items());
        shelf.slots[1] = Some(LocalStack { item: "minecraft:book".into(), count: 1, ..Default::default() });
        shelf.slots[5] = Some(LocalStack { item: "minecraft:enchanted_book".into(), count: 1, ..Default::default() });
        shelf.last_interacted = 5;
        assert_eq!(shelf.analog_signal(), 6);
        let occupied = occupied_state(&table, state, &shelf.slots).unwrap();
        let key = table.variant_key(occupied);
        assert!(key.contains("facing=south"), "{key}");
        assert!(key.contains("slot_1_occupied=true"), "{key}");
        assert!(key.contains("slot_5_occupied=true"), "{key}");
        assert!(key.contains("slot_0_occupied=false"), "{key}");
        shelf.slots[1] = None;
        let occupied = occupied_state(&table, occupied, &shelf.slots).unwrap();
        let key = table.variant_key(occupied);
        assert!(key.contains("slot_1_occupied=false"), "{key}");
        assert!(key.contains("slot_5_occupied=true"), "{key}");
    }

    #[test]
    fn books_and_sounds_match_26_4() {
        assert!(is_book("minecraft:book"));
        assert!(is_book("minecraft:knowledge_book"));
        assert!(is_book("minecraft:enchanted_book"));
        assert!(!is_book("minecraft:paper"));
        assert_eq!(sound_event(true, false), "minecraft:block.chiseled_bookshelf.insert");
        assert_eq!(sound_event(true, true), "minecraft:block.chiseled_bookshelf.insert_enchanted");
        assert_eq!(sound_event(false, false), "minecraft:block.chiseled_bookshelf.pickup");
        assert_eq!(sound_event(false, true), "minecraft:block.chiseled_bookshelf.pickup_enchanted");
    }
}
