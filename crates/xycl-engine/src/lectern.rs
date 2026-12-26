//! Single-player lecterns.
//!
//! The 26.4 client blockstate for `minecraft:lectern` only stores `facing`; the
//! book, page and the two-tick powered pulse live in block-entity style side data
//! that the engine tracks (book/page in the local lectern map, redstone strength
//! in `World::lectern_signals` and the pulse in `World::lectern_powered`). A
//! lectern menu exposes only slot 0 (the book) and has no player inventory slots,
//! matching 26.4 `LecternMenu`. Book page counts come from
//! `LocalItemComponents::book_pages`; books without stored pages count as one
//! page. Shulker boxes and hoppers do not interact with lecterns.

use xycl_render::blockstate::BlockStateTable;

use crate::LocalStack;

pub fn is_lectern(name: &str) -> bool {
    name == "minecraft:lectern"
}

pub fn is_lectern_book(item: &str) -> bool {
    matches!(item, "minecraft:written_book" | "minecraft:writable_book")
}

/// Lectern placement state: 26.4 `LecternBlock.getStateForPlacement` sets
/// `facing` to the opposite of the player's horizontal look direction (the
/// engine yaw 0 looks south, so a lectern placed at yaw 0 faces north).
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
    table.find_state("minecraft:lectern", &[("facing", facing)])
}

/// Page count of a book stack: stored `book_pages` length, or one page for
/// books handed out without page components.
pub fn page_count(book: &LocalStack) -> i32 {
    if !is_lectern_book(&book.item) {
        return 0;
    }
    (book.components.book_pages.len() as i32).max(1)
}

pub fn clamp_page(page: i32, page_count: i32) -> i32 {
    page.clamp(0, (page_count - 1).max(0))
}

/// 26.4 `LecternBlockEntity.getRedstoneSignal`:
/// `floor((pageCount > 1 ? page / (pageCount - 1) : 1) * 14) + (hasBook ? 1 : 0)`.
pub fn redstone_signal(page: i32, page_count: i32, has_book: bool) -> i32 {
    if !has_book {
        return 0;
    }
    let progress = if page_count > 1 {
        page as f32 / (page_count as f32 - 1.0)
    } else {
        1.0
    };
    (progress * 14.0).floor() as i32 + 1
}

/// Page after pressing a lectern menu button: 1 = previous, 2 = next, buttons
/// >= 100 jump to page `button - 100`.
pub fn button_page(page: i32, page_count: i32, button: i32) -> i32 {
    match button {
        1 => clamp_page(page - 1, page_count),
        2 => clamp_page(page + 1, page_count),
        b if b >= 100 => clamp_page(b - 100, page_count),
        _ => page,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use xycl_game::drops::LocalItemComponents;

    fn book(item: &str, pages: &[&str]) -> LocalStack {
        LocalStack {
            item: item.to_string(),
            count: 1,
            components: LocalItemComponents {
                book_pages: pages.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            ..Default::default()
        }
    }

    #[test]
    fn lectern_books_and_pages_are_recognised() {
        assert!(is_lectern_book("minecraft:written_book"));
        assert!(is_lectern_book("minecraft:writable_book"));
        assert!(!is_lectern_book("minecraft:book"));
        assert!(!is_lectern_book("minecraft:paper"));
        assert_eq!(page_count(&book("minecraft:written_book", &["a", "b", "c"])), 3);
        assert_eq!(page_count(&book("minecraft:writable_book", &[])), 1);
        assert_eq!(page_count(&book("minecraft:paper", &["a"])), 0);
    }

    #[test]
    fn lectern_redstone_signal_follows_page_progress() {
        assert_eq!(redstone_signal(0, 1, true), 15);
        assert_eq!(redstone_signal(0, 2, true), 1);
        assert_eq!(redstone_signal(1, 2, true), 15);
        assert_eq!(redstone_signal(1, 15, true), 2);
        assert_eq!(redstone_signal(14, 15, true), 15);
        assert_eq!(redstone_signal(7, 15, true), 8);
        assert_eq!(redstone_signal(2, 3, false), 0);
        assert_eq!(page_count(&book("minecraft:written_book", &["a", "b"])), 2);
    }

    #[test]
    fn lectern_buttons_clamp_pages_and_jump() {
        assert_eq!(clamp_page(5, 3), 2);
        assert_eq!(clamp_page(-1, 3), 0);
        assert_eq!(clamp_page(0, 0), 0);
        assert_eq!(button_page(0, 4, 1), 0);
        assert_eq!(button_page(1, 4, 1), 0);
        assert_eq!(button_page(1, 4, 2), 2);
        assert_eq!(button_page(3, 4, 2), 3);
        assert_eq!(button_page(0, 4, 102), 2);
        assert_eq!(button_page(3, 4, 150), 3);
        assert_eq!(button_page(2, 4, 3), 2);
    }

    #[test]
    fn lectern_placement_faces_the_player_look_direction() {
        let table = BlockStateTable::load();
        let state = placement_state(&table, 0.0).unwrap();
        assert_eq!(table.block_name(state), Some("minecraft:lectern"));
        assert_eq!(xycl_render::blockstate::parse_props(table.variant_key(state)).get("facing").copied(), Some("north"));
        let north = placement_state(&table, 180.0).unwrap();
        assert_eq!(xycl_render::blockstate::parse_props(table.variant_key(north)).get("facing").copied(), Some("south"));
        let east = placement_state(&table, -90.0).unwrap();
        assert_eq!(xycl_render::blockstate::parse_props(table.variant_key(east)).get("facing").copied(), Some("west"));
        let west = placement_state(&table, 90.0).unwrap();
        assert_eq!(xycl_render::blockstate::parse_props(table.variant_key(west)).get("facing").copied(), Some("east"));
    }
}
