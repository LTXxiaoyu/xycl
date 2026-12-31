use std::collections::BTreeMap;

use xycl_game::drops::{LocalFireworkExplosion, LocalFireworks, LocalItemComponents};

use crate::craft::{self, FireworkRocketRecipe, FireworkStarRecipe, FireworkStarFadeRecipe};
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

fn shape_for(recipes: &craft::Recipes, recipe: &FireworkStarRecipe, item: &str) -> Option<i32> {
    recipe.shapes.iter().find(|(_, ing)| recipes.ingredient_matches(ing, item)).map(|(id, _)| *id)
}

fn firework_rocket(grid: &[Option<LocalStack>], state_of: &dyn Fn(&str) -> u32, recipes: &craft::Recipes) -> Option<(LocalStack, Consumption)> {
    let items = occupied(grid);
    if items.len() < 2 { return None; }
    for r in recipes.firework_rocket_recipes() {
        let (mut has_shell, mut fuel, mut ok) = (false, 0i32, true);
        for (_, stack) in &items {
            if recipes.ingredient_matches(&r.shell, &stack.item) {
                if has_shell { ok = false; break; }
                has_shell = true;
            } else if recipes.ingredient_matches(&r.fuel, &stack.item) {
                fuel += 1;
                if fuel > 3 { ok = false; break; }
            } else if !recipes.ingredient_matches(&r.star, &stack.item) {
                ok = false;
                break;
            }
        }
        if !ok || !has_shell || fuel < 1 { continue; }
        let explosions = items.iter()
            .filter(|(_, stack)| recipes.ingredient_matches(&r.star, &stack.item))
            .filter_map(|(_, stack)| stack.components.firework_explosion.clone())
            .collect();
        let result = LocalStack {
            item: r.result.clone(),
            state: state_of(&r.result),
            count: r.count,
            components: LocalItemComponents {
                fireworks: Some(LocalFireworks { flight_duration: fuel, explosions }),
                ..Default::default()
            },
            ..Default::default()
        };
        return Some((result, Consumption::All));
    }
    None
}

fn firework_star(grid: &[Option<LocalStack>], state_of: &dyn Fn(&str) -> u32, recipes: &craft::Recipes) -> Option<(LocalStack, Consumption)> {
    let items = occupied(grid);
    if items.len() < 2 { return None; }
    for r in recipes.firework_star_recipes() {
        let mut has_twinkle = false;
        let mut has_trail = false;
        let mut has_fuel = false;
        let mut has_dye = false;
        let mut has_shape = false;
        let mut ok = true;
        for (_, stack) in &items {
            let item = &stack.item;
            if recipes.ingredient_matches(&r.twinkle, item) {
                if has_twinkle { ok = false; break; }
                has_twinkle = true;
            } else if recipes.ingredient_matches(&r.trail, item) {
                if has_trail { ok = false; break; }
                has_trail = true;
            } else if recipes.ingredient_matches(&r.fuel, item) {
                if has_fuel { ok = false; break; }
                has_fuel = true;
            } else if recipes.ingredient_matches(&r.dye, item) && craft::firework_dye_tint(item).is_some() {
                has_dye = true;
            } else if shape_for(recipes, r, item).is_some() {
                if has_shape { ok = false; break; }
                has_shape = true;
            } else {
                ok = false;
                break;
            }
        }
        if !ok || !has_fuel || !has_dye { continue; }
        let mut trail = false;
        let mut twinkle = false;
        let mut shape = 0i32;
        let mut colors = Vec::new();
        for (_, stack) in &items {
            let item = &stack.item;
            if let Some(id) = shape_for(recipes, r, item) {
                shape = id;
            } else if recipes.ingredient_matches(&r.twinkle, item) {
                twinkle = true;
            } else if recipes.ingredient_matches(&r.trail, item) {
                trail = true;
            } else if recipes.ingredient_matches(&r.dye, item) {
                if let Some(tint) = craft::firework_dye_tint(item) { colors.push(tint); }
            }
        }
        let result = LocalStack {
            item: r.result.clone(),
            state: state_of(&r.result),
            count: r.count,
            components: LocalItemComponents {
                firework_explosion: Some(LocalFireworkExplosion {
                    shape,
                    colors,
                    fade_colors: Vec::new(),
                    has_trail: trail,
                    has_twinkle: twinkle,
                }),
                ..Default::default()
            },
            ..Default::default()
        };
        return Some((result, Consumption::All));
    }
    None
}

fn firework_star_fade(grid: &[Option<LocalStack>], state_of: &dyn Fn(&str) -> u32, recipes: &craft::Recipes) -> Option<(LocalStack, Consumption)> {
    let items = occupied(grid);
    if items.len() < 2 { return None; }
    for r in recipes.firework_star_fade_recipes() {
        let mut target: Option<&LocalStack> = None;
        let mut colors = Vec::new();
        let mut ok = true;
        for (_, stack) in &items {
            let item = &stack.item;
            if recipes.ingredient_matches(&r.dye, item) && craft::firework_dye_tint(item).is_some() {
                if let Some(tint) = craft::firework_dye_tint(item) { colors.push(tint); }
            } else if recipes.ingredient_matches(&r.target, item) {
                if target.is_some() { ok = false; break; }
                target = Some(stack);
            } else {
                ok = false;
                break;
            }
        }
        let (Some(target), true) = (target, ok) else { continue };
        if colors.is_empty() { continue; }
        let mut result = target.clone();
        result.item = r.result.clone();
        result.state = state_of(&r.result);
        result.count = r.count;
        result.damage = 0;
        let explosion = match result.components.firework_explosion.clone() {
            Some(mut e) => { e.fade_colors = colors; e }
            None => LocalFireworkExplosion { fade_colors: colors, ..Default::default() },
        };
        result.components.firework_explosion = Some(explosion);
        return Some((result, Consumption::All));
    }
    None
}

pub fn special_result(grid: &[Option<LocalStack>], size: usize, state_of: &dyn Fn(&str) -> u32, maps: Option<&[LocalMap]>) -> Option<(LocalStack, Consumption)> {
    special_result_with_recipes(grid, size, state_of, maps, &craft::Recipes::default())
}

pub fn special_result_with_recipes(grid: &[Option<LocalStack>], size: usize, state_of: &dyn Fn(&str) -> u32, maps: Option<&[LocalMap]>, recipes: &craft::Recipes) -> Option<(LocalStack, Consumption)> {
    if let Some(out) = banner_duplicate(grid) { return Some(out); }
    if let Some(out) = repair_item(grid, state_of) { return Some(out); }
    if let Some(out) = shield_decoration(grid) { return Some(out); }
    if let Some(out) = book_cloning(grid) { return Some(out); }
    if size == 3 { if let Some(out) = map_extending(grid, state_of, maps) { return Some(out); } }
    if let Some(out) = firework_rocket(grid, state_of, recipes) { return Some(out); }
    if let Some(out) = firework_star(grid, state_of, recipes) { return Some(out); }
    if let Some(out) = firework_star_fade(grid, state_of, recipes) { return Some(out); }
    None
}

pub fn special_consumption(grid: &[Option<LocalStack>], size: usize, maps: Option<&[LocalMap]>) -> Option<Consumption> {
    special_result(grid, size, &|_| 0, maps).map(|(_, consumption)| consumption)
}

pub fn special_consumption_with_recipes(grid: &[Option<LocalStack>], size: usize, maps: Option<&[LocalMap]>, recipes: &craft::Recipes) -> Option<Consumption> {
    special_result_with_recipes(grid, size, &|_| 0, maps, recipes).map(|(_, consumption)| consumption)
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

pub fn consume_grid_with_recipes(grid: &mut [Option<LocalStack>], size: usize, maps: Option<&[LocalMap]>, recipes: &craft::Recipes) -> bool {
    let Some(consumption) = special_consumption_with_recipes(grid, size, maps, recipes) else { return false; };
    consume_special(grid, consumption);
    true
}

pub fn crafting_remainder(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:water_bucket" | "minecraft:lava_bucket" | "minecraft:milk_bucket" => Some("minecraft:bucket"),
        "minecraft:dragon_breath" | "minecraft:honey_bottle" => Some("minecraft:glass_bottle"),
        _ => None,
    }
}

pub fn remaining_for_slot(cell: &Option<LocalStack>, keep: Option<usize>, idx: usize, state_of: &dyn Fn(&str) -> u32) -> Option<LocalStack> {
    let stack = cell.as_ref()?;
    if keep == Some(idx) {
        let mut copy = stack.clone();
        copy.count = 1;
        return Some(copy);
    }
    let remainder = crafting_remainder(&stack.item)?;
    Some(LocalStack { item: remainder.to_string(), state: state_of(remainder), count: 1, ..Default::default() })
}

pub fn consume_special_with_remainder(grid: &mut [Option<LocalStack>], consumption: Consumption, state_of: &dyn Fn(&str) -> u32) {
    let keep = match consumption {
        Consumption::All => None,
        Consumption::Keep(index) => Some(index),
    };
    for i in 0..grid.len() {
        if let Some(remainder) = remaining_for_slot(&grid[i], keep, i, state_of) {
            grid[i] = Some(remainder);
            continue;
        }
        let Some(stack) = grid[i].as_mut() else { continue; };
        stack.count -= 1;
        if stack.count <= 0 { grid[i] = None; }
    }
}

pub fn consume_grid_with_remainder(grid: &mut [Option<LocalStack>], size: usize, maps: Option<&[LocalMap]>, recipes: &craft::Recipes, state_of: &dyn Fn(&str) -> u32) -> bool {
    let Some((_, consumption)) = special_result_with_recipes(grid, size, state_of, maps, recipes) else { return false; };
    consume_special_with_remainder(grid, consumption, state_of);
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

    fn firework_recipes() -> craft::Recipes {
        let recipes = vec![
            ("rocket.json".to_string(), r##"{"type":"minecraft:crafting_special_firework_rocket","fuel":"minecraft:gunpowder","result":{"count":3,"id":"minecraft:firework_rocket"},"shell":"minecraft:paper","star":"minecraft:firework_star"}"##.to_string()),
            ("star.json".to_string(), r##"{"type":"minecraft:crafting_special_firework_star","dye":"#minecraft:dyes","fuel":"minecraft:gunpowder","result":{"id":"minecraft:firework_star"},"shapes":{"burst":"minecraft:feather","creeper":"#minecraft:skulls","large_ball":"minecraft:fire_charge","star":"minecraft:gold_nugget"},"trail":"minecraft:diamond","twinkle":"minecraft:glowstone_dust"}"##.to_string()),
            ("fade.json".to_string(), r##"{"type":"minecraft:crafting_special_firework_star_fade","dye":"#minecraft:dyes","result":{"id":"minecraft:firework_star"},"target":"minecraft:firework_star"}"##.to_string()),
        ];
        let tags = vec![
            ("data/minecraft/tags/item/dyes.json".to_string(), r##"{"values":["minecraft:red_dye","minecraft:blue_dye","minecraft:lime_dye"]}"##.to_string()),
            ("data/minecraft/tags/item/skulls.json".to_string(), r##"{"values":["minecraft:creeper_head"]}"##.to_string()),
        ];
        craft::Recipes::from_json(&recipes, &tags)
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

    #[test]
    fn firework_rocket_collects_star_explosions_and_caps_fuel() {
        let recipes = firework_recipes();
        let mut a = stack("minecraft:firework_star", 1);
        a.components.firework_explosion = Some(LocalFireworkExplosion { shape: 2, colors: vec![11743532], fade_colors: vec![], has_trail: true, has_twinkle: false });
        let mut b = stack("minecraft:firework_star", 1);
        b.components.firework_explosion = Some(LocalFireworkExplosion { shape: 3, colors: vec![2437522], fade_colors: vec![4312372], has_trail: false, has_twinkle: true });
        let mut plain = stack("minecraft:firework_star", 1);
        plain.item = "minecraft:firework_star".to_string();
        let mut g = vec![None; 9];
        g[0] = Some(stack("minecraft:paper", 1));
        g[1] = Some(stack("minecraft:gunpowder", 2));
        g[2] = Some(a.clone());
        g[3] = Some(b.clone());
        g[4] = Some(plain);
        g[5] = Some(stack("minecraft:gunpowder", 1));
        let (result, consumption) = special_result_with_recipes(&g, 3, &|_| 4, None, &recipes).unwrap();
        assert_eq!(consumption, Consumption::All);
        assert_eq!(result.item, "minecraft:firework_rocket");
        assert_eq!((result.state, result.count), (4, 3));
        let fw = result.components.fireworks.clone().unwrap();
        assert_eq!(fw.flight_duration, 2);
        assert_eq!(fw.explosions, vec![a.components.firework_explosion.clone().unwrap(), b.components.firework_explosion.clone().unwrap()]);
        let mut next = g.clone();
        assert!(consume_grid_with_recipes(&mut next, 3, None, &recipes));
        assert!(next[0].is_none());
        assert_eq!(next[1].as_ref().unwrap().count, 1);
        assert!(next[2].is_none());
        assert!(next[3].is_none());
        let mut too_many = g.clone();
        too_many[6] = Some(stack("minecraft:gunpowder", 1));
        too_many[7] = Some(stack("minecraft:gunpowder", 1));
        assert!(special_result_with_recipes(&too_many, 3, &|_| 4, None, &recipes).is_none());
        assert!(special_result_with_recipes(&[Some(stack("minecraft:paper", 1)), None, None, None], 2, &|_| 4, None, &recipes).is_none());
    }

    #[test]
    fn firework_star_uses_shape_dyes_trail_and_twinkle() {
        let recipes = firework_recipes();
        let g = grid(&[(0, "minecraft:gunpowder", 1), (1, "minecraft:red_dye", 2), (2, "minecraft:blue_dye", 1), (3, "minecraft:gold_nugget", 1), (4, "minecraft:diamond", 1), (5, "minecraft:glowstone_dust", 1)]);
        let (result, consumption) = special_result_with_recipes(&g, 3, &|_| 7, None, &recipes).unwrap();
        assert_eq!(consumption, Consumption::All);
        assert_eq!((result.item.as_str(), result.state, result.count), ("minecraft:firework_star", 7, 1));
        assert_eq!(result.components.firework_explosion, Some(LocalFireworkExplosion {
            shape: 2,
            colors: vec![11743532, 2437522],
            fade_colors: vec![],
            has_trail: true,
            has_twinkle: true,
        }));
        let creeper = grid(&[(0, "minecraft:gunpowder", 1), (1, "minecraft:lime_dye", 1), (2, "minecraft:creeper_head", 1)]);
        let (result, _) = special_result_with_recipes(&creeper, 3, &|_| 7, None, &recipes).unwrap();
        assert_eq!(result.components.firework_explosion.as_ref().unwrap().shape, 3);
        let default_shape = grid(&[(0, "minecraft:gunpowder", 1), (1, "minecraft:red_dye", 1)]);
        let (result, _) = special_result_with_recipes(&default_shape, 2, &|_| 7, None, &recipes).unwrap();
        assert_eq!(result.components.firework_explosion.as_ref().unwrap().shape, 0);
        let duplicate_fuel = grid(&[(0, "minecraft:gunpowder", 1), (1, "minecraft:gunpowder", 1), (2, "minecraft:red_dye", 1)]);
        assert!(special_result_with_recipes(&duplicate_fuel, 2, &|_| 7, None, &recipes).is_none());
        let no_dye = grid(&[(0, "minecraft:gunpowder", 1), (1, "minecraft:feather", 1)]);
        assert!(special_result_with_recipes(&no_dye, 2, &|_| 7, None, &recipes).is_none());
        let duplicate_shape = grid(&[(0, "minecraft:gunpowder", 1), (1, "minecraft:red_dye", 1), (2, "minecraft:feather", 1), (3, "minecraft:gold_nugget", 1)]);
        assert!(special_result_with_recipes(&duplicate_shape, 2, &|_| 7, None, &recipes).is_none());
    }

    #[test]
    fn firework_star_fade_keeps_target_components_and_sets_fade_colors() {
        let recipes = firework_recipes();
        let mut target = stack("minecraft:firework_star", 2);
        target.components.name = Some("Boom".to_string());
        target.components.firework_explosion = Some(LocalFireworkExplosion { shape: 4, colors: vec![111], fade_colors: vec![222], has_trail: true, has_twinkle: true });
        let g = grid(&[(0, "minecraft:red_dye", 2), (1, "minecraft:firework_star", 2), (2, "minecraft:lime_dye", 1)]);
        let g = {
            let mut g = g;
            g[1] = Some(target.clone());
            g
        };
        let (result, consumption) = special_result_with_recipes(&g, 3, &|_| 8, None, &recipes).unwrap();
        assert_eq!(consumption, Consumption::All);
        assert_eq!((result.item.as_str(), result.state, result.count, result.damage), ("minecraft:firework_star", 8, 1, 0));
        assert_eq!(result.components.name.as_deref(), Some("Boom"));
        assert_eq!(result.components.firework_explosion, Some(LocalFireworkExplosion {
            shape: 4,
            colors: vec![111],
            fade_colors: vec![11743532, 4312372],
            has_trail: true,
            has_twinkle: true,
        }));
        let mut next = g.clone();
        assert!(consume_grid_with_recipes(&mut next, 3, None, &recipes));
        assert_eq!(next[0].as_ref().unwrap().count, 1);
        assert_eq!(next[1].as_ref().unwrap().count, 1);
        assert!(next[2].is_none());
        let mut plain = stack("minecraft:firework_star", 1);
        plain.components.firework_explosion = None;
        let g = grid(&[(0, "minecraft:red_dye", 1), (1, "minecraft:firework_star", 1)]);
        let g = {
            let mut g = g;
            g[1] = Some(plain);
            g
        };
        let (result, _) = special_result_with_recipes(&g, 2, &|_| 8, None, &recipes).unwrap();
        assert_eq!(result.components.firework_explosion, Some(LocalFireworkExplosion { shape: 0, colors: vec![], fade_colors: vec![11743532], has_trail: false, has_twinkle: false }));
        let two_targets = grid(&[(0, "minecraft:red_dye", 1), (1, "minecraft:firework_star", 1), (2, "minecraft:firework_star", 1)]);
        assert!(special_result_with_recipes(&two_targets, 2, &|_| 8, None, &recipes).is_none());
    }

    #[test]
    fn crafting_remainders_replace_consumed_slots_and_keep_hands_back_copies() {
        assert_eq!(crafting_remainder("minecraft:water_bucket"), Some("minecraft:bucket"));
        assert_eq!(crafting_remainder("minecraft:lava_bucket"), Some("minecraft:bucket"));
        assert_eq!(crafting_remainder("minecraft:milk_bucket"), Some("minecraft:bucket"));
        assert_eq!(crafting_remainder("minecraft:dragon_breath"), Some("minecraft:glass_bottle"));
        assert_eq!(crafting_remainder("minecraft:honey_bottle"), Some("minecraft:glass_bottle"));
        assert_eq!(crafting_remainder("minecraft:stone"), None);
        let state_of = |item: &str| match item { "minecraft:bucket" => 11u32, "minecraft:glass_bottle" => 12u32, _ => 0u32 };
        let mut g = vec![Some(stack("minecraft:milk_bucket", 2)), Some(stack("minecraft:stone", 1))];
        consume_special_with_remainder(&mut g, Consumption::All, &state_of);
        assert_eq!(g[0].as_ref().unwrap().item, "minecraft:bucket");
        assert_eq!(g[0].as_ref().unwrap().state, 11);
        assert_eq!(g[0].as_ref().unwrap().count, 1);
        assert!(g[1].is_none());
        let mut keep = vec![Some(stack("minecraft:written_book", 3)), Some(stack("minecraft:honey_bottle", 1))];
        consume_special_with_remainder(&mut keep, Consumption::Keep(0), &state_of);
        assert_eq!(keep[0].as_ref().unwrap().item, "minecraft:written_book");
        assert_eq!(keep[0].as_ref().unwrap().count, 1);
        assert_eq!(keep[1].as_ref().unwrap().item, "minecraft:glass_bottle");
        assert_eq!(keep[1].as_ref().unwrap().state, 12);
    }
}
