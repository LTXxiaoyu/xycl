use std::collections::BTreeMap;

use xycl_game::drops::LocalItemComponents;

use crate::maps::LocalMap;
use crate::{banners, local_grindstone_is_curse, local_tool_max_damage, LocalStack};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Consumption {
    All,
    Keep(usize),
}

fn occupied(grid: &[Option<LocalStack>]) -> Vec<(usize, &LocalStack)> {
    grid.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|st| (i, st))).collect()
}

fn banner_duplicate(grid: &[Option<LocalStack>]) -> Option<(LocalStack, Consumption)> {
    let items = occupied(grid);
    if items.len() != 2 { return None; }
    let (ia, a) = items[0];
    let (ib, b) = items[1];
    if a.item != b.item || !banners::is_banner_item(&a.item) { return None; }
    let pa = &a.components.banner_patterns;
    let pb = &b.components.banner_patterns;
    let (source, _blank) = if pa.is_empty() && !pb.is_empty() && pb.len() <= banners::MAX_PATTERNS {
        (ib, ia)
    } else if pb.is_empty() && !pa.is_empty() && pa.len() <= banners::MAX_PATTERNS {
        (ia, ib)
    } else {
        return None;
    };
    let mut result = grid[source].clone()?;
    result.count = 1;
    result.damage = 0;
    Some((result, Consumption::Keep(source)))
}

fn repair_item(grid: &[Option<LocalStack>], state_of: &dyn Fn(&str) -> u32) -> Option<(LocalStack, Consumption)> {
    let items = occupied(grid);
    if items.len() != 2 { return None; }
    let (_, a) = items[0];
    let (_, b) = items[1];
    if a.item != b.item || a.count != 1 || b.count != 1 { return None; }
    let max_a = local_tool_max_damage(&a.item)?;
    let max_b = local_tool_max_damage(&b.item)?;
    let durability = max_a.max(max_b);
    let remaining = (max_a - a.damage) + (max_b - b.damage) + durability * 5 / 100;
    let mut curses: BTreeMap<String, i32> = BTreeMap::new();
    for (id, level) in a.components.enchantments.iter().chain(b.components.enchantments.iter()) {
        if !local_grindstone_is_curse(id) { continue; }
        let entry = curses.entry(id.clone()).or_insert(0);
        if *level > *entry { *entry = *level; }
    }
    let result = LocalStack {
        item: a.item.clone(),
        state: state_of(&a.item),
        count: 1,
        damage: (durability - remaining).max(0),
        components: LocalItemComponents { enchantments: curses.into_iter().collect(), ..Default::default() },
    };
    Some((result, Consumption::All))
}

fn shield_decoration(grid: &[Option<LocalStack>]) -> Option<(LocalStack, Consumption)> {
    let items = occupied(grid);
    if items.len() != 2 { return None; }
    let (ia, a) = items[0];
    let (ib, b) = items[1];
    let (shield_idx, banner_idx) = if banners::is_banner_item(&a.item) && b.item == "minecraft:shield" {
        (ib, ia)
    } else if banners::is_banner_item(&b.item) && a.item == "minecraft:shield" {
        (ia, ib)
    } else {
        return None;
    };
    let shield = grid[shield_idx].as_ref()?;
    let banner = grid[banner_idx].as_ref()?;
    if !shield.components.banner_patterns.is_empty() { return None; }
    let mut result = shield.clone();
    result.count = 1;
    result.components.banner_patterns = banner.components.banner_patterns.clone();
    result.components.base_color = banners::color_index(&banner.item);
    Some((result, Consumption::All))
}

fn book_cloning(grid: &[Option<LocalStack>]) -> Option<(LocalStack, Consumption)> {
    let mut source: Option<(usize, &LocalStack)> = None;
    let mut materials = 0i32;
    for (i, cell) in grid.iter().enumerate() {
        let Some(stack) = cell.as_ref() else { continue; };
        if stack.item == "minecraft:written_book" {
            if source.is_some() { return None; }
            if !(0..=1).contains(&stack.components.book_generation) { return None; }
            source = Some((i, stack));
        } else if stack.item == "minecraft:writable_book" {
            materials += 1;
        } else {
            return None;
        }
    }
    let (source_idx, src) = source?;
    if materials < 1 { return None; }
    let mut result = src.clone();
    result.item = "minecraft:written_book".to_string();
    result.count = materials;
    result.damage = 0;
    result.components.book_generation = src.components.book_generation + 1;
    Some((result, Consumption::Keep(source_idx)))
}

fn map_extending(grid: &[Option<LocalStack>], state_of: &dyn Fn(&str) -> u32, maps: Option<&[LocalMap]>) -> Option<(LocalStack, Consumption)> {
    if grid.len() != 9 { return None; }
    let maps = maps?;
    for (i, cell) in grid.iter().enumerate() {
        let stack = cell.as_ref()?;
        if i == 4 {
            if stack.item != "minecraft:filled_map" { return None; }
        } else if stack.item != "minecraft:paper" {
            return None;
        }
    }
    let center = grid[4].as_ref()?;
    let id = center.components.map_id?;
    if !maps.iter().any(|m| m.id == id && m.scale < 4) { return None; }
    let mut result = center.clone();
    result.state = state_of("minecraft:filled_map");
    result.count = 1;
    result.damage = 0;
    result.components.map_post_processing = Some(1);
    Some((result, Consumption::All))
}

pub fn special_result(grid: &[Option<LocalStack>], size: usize, state_of: &dyn Fn(&str) -> u32, maps: Option<&[LocalMap]>) -> Option<(LocalStack, Consumption)> {
    if let Some(out) = banner_duplicate(grid) { return Some(out); }
    if let Some(out) = repair_item(grid, state_of) { return Some(out); }
    if let Some(out) = shield_decoration(grid) { return Some(out); }
    if let Some(out) = book_cloning(grid) { return Some(out); }
    if size == 3 { if let Some(out) = map_extending(grid, state_of, maps) { return Some(out); } }
    None
}

pub fn special_consumption(grid: &[Option<LocalStack>], size: usize, maps: Option<&[LocalMap]>) -> Option<Consumption> {
    special_result(grid, size, &|_| 0, maps).map(|(_, consumption)| consumption)
}

pub fn consume_special(grid: &mut [Option<LocalStack>], consumption: Consumption) {
    let keep = match consumption {
        Consumption::All => None,
        Consumption::Keep(index) => Some(index),
    };
    for (i, cell) in grid.iter_mut().enumerate() {
        if Some(i) == keep { continue; }
        let Some(stack) = cell.as_mut() else { continue; };
        stack.count -= 1;
        if stack.count <= 0 { *cell = None; }
    }
}

pub fn consume_grid(grid: &mut [Option<LocalStack>], size: usize, maps: Option<&[LocalMap]>) -> bool {
    let Some(consumption) = special_consumption(grid, size, maps) else { return false; };
    consume_special(grid, consumption);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::maps::LocalMap;

    fn stack(item: &str, count: i32) -> LocalStack {
        LocalStack { item: item.to_string(), state: 5, count, ..Default::default() }
    }

    fn grid(items: &[(usize, &str, i32)]) -> Vec<Option<LocalStack>> {
        let mut out = vec![None; 9];
        for &(slot, item, count) in items {
            out[slot] = Some(stack(item, count));
        }
        out
    }

    #[test]
    fn repair_item_combines_durability_and_keeps_only_curses() {
        let mut a = stack("minecraft:diamond_sword", 1);
        a.damage = 1500;
        a.components.name = Some("A".to_string());
        a.components.enchantments = vec![("minecraft:sharpness".to_string(), 5), ("minecraft:binding_curse".to_string(), 1)];
        let mut b = stack("minecraft:diamond_sword", 1);
        b.damage = 1400;
        b.components.enchantments = vec![("minecraft:unbreaking".to_string(), 3), ("minecraft:binding_curse".to_string(), 1)];
        let g = vec![Some(a), Some(b), None, None];
        let (result, consumption) = special_result(&g, 2, &|_| 9, None).unwrap();
        assert_eq!(consumption, Consumption::All);
        assert_eq!(result.item, "minecraft:diamond_sword");
        assert_eq!(result.state, 9);
        assert_eq!(result.count, 1);
        assert_eq!(result.damage, 1261);
        assert_eq!(result.components.enchantments, vec![("minecraft:binding_curse".to_string(), 1)]);
        assert_eq!(result.components.name, None);
        let too_many = vec![Some(stack("minecraft:diamond_sword", 2)), Some(stack("minecraft:diamond_sword", 1))];
        assert!(special_result(&too_many, 2, &|_| 9, None).is_none());
        let different = vec![Some(stack("minecraft:diamond_sword", 1)), Some(stack("minecraft:diamond_pickaxe", 1))];
        assert!(special_result(&different, 2, &|_| 9, None).is_none());
    }

    #[test]
    fn shield_decoration_copies_banner_patterns_and_keeps_shield_components() {
        let mut banner = stack("minecraft:red_banner", 1);
        banner.components.banner_patterns = vec![("minecraft:stripe_top".to_string(), 14)];
        let mut shield = stack("minecraft:shield", 3);
        shield.damage = 20;
        shield.components.name = Some("Guard".to_string());
        let g = vec![Some(banner), Some(shield), None, None];
        let (result, consumption) = special_result(&g, 2, &|_| 9, None).unwrap();
        assert_eq!(consumption, Consumption::All);
        assert_eq!(result.item, "minecraft:shield");
        assert_eq!(result.count, 1);
        assert_eq!(result.damage, 20);
        assert_eq!(result.components.name.as_deref(), Some("Guard"));
        assert_eq!(result.components.banner_patterns, vec![("minecraft:stripe_top".to_string(), 14)]);
        assert_eq!(result.components.base_color, Some(14));
        let mut patterned = stack("minecraft:shield", 1);
        patterned.components.banner_patterns = vec![("minecraft:cross".to_string(), 1)];
        assert!(special_result(&[Some(stack("minecraft:red_banner", 1)), Some(patterned), None, None], 2, &|_| 9, None).is_none());
        assert!(special_result(&[Some(stack("minecraft:red_banner", 1)), None, None, None], 2, &|_| 9, None).is_none());
    }

    #[test]
    fn book_cloning_counts_material_stacks_and_keeps_source() {
        let mut source = stack("minecraft:written_book", 1);
        source.components.book_pages = vec!["page one".to_string(), "page two".to_string()];
        source.components.book_generation = 0;
        let g = vec![Some(source.clone()), Some(stack("minecraft:writable_book", 5)), Some(stack("minecraft:writable_book", 2)), None];
        let (result, consumption) = special_result(&g, 2, &|_| 9, None).unwrap();
        assert_eq!(consumption, Consumption::Keep(0));
        assert_eq!(result.item, "minecraft:written_book");
        assert_eq!(result.count, 2);
        assert_eq!(result.components.book_generation, 1);
        assert_eq!(result.components.book_pages, vec!["page one".to_string(), "page two".to_string()]);
        let mut next = g.clone();
        assert!(consume_grid(&mut next, 2, None));
        assert_eq!(next[0].as_ref().unwrap().count, 1);
        assert_eq!(next[1].as_ref().unwrap().count, 4);
        assert_eq!(next[2].as_ref().unwrap().count, 1);
        let mut too_new = source.clone();
        too_new.components.book_generation = 2;
        assert!(special_result(&[Some(too_new), Some(stack("minecraft:writable_book", 1)), None, None], 2, &|_| 9, None).is_none());
        assert!(special_result(&[Some(source.clone()), None, None, None], 2, &|_| 9, None).is_none());
    }

    #[test]
    fn map_extending_requires_paper_ring_and_extendable_map() {
        let mut held = stack("minecraft:filled_map", 1);
        held.components.map_id = Some(3);
        let mut g = vec![Some(stack("minecraft:paper", 2)); 9];
        g[4] = Some(held);
        let maps = vec![LocalMap::fresh(3, 0, 0, 1)];
        let (result, consumption) = special_result(&g, 3, &|_| 7, Some(&maps)).unwrap();
        assert_eq!(consumption, Consumption::All);
        assert_eq!(result.item, "minecraft:filled_map");
        assert_eq!(result.count, 1);
        assert_eq!(result.components.map_id, Some(3));
        assert_eq!(result.components.map_post_processing, Some(1));
        let maxed = vec![LocalMap::fresh(3, 0, 0, 4)];
        assert!(special_result(&g, 3, &|_| 7, Some(&maxed)).is_none());
        assert!(special_result(&g, 3, &|_| 7, None).is_none());
        let empty = vec![LocalMap::fresh(9, 0, 0, 0)];
        assert!(special_result(&g, 3, &|_| 7, Some(&empty)).is_none());
        assert!(special_result(&g, 2, &|_| 7, Some(&maps)).is_none());
    }
}
