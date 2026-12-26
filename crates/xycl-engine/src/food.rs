//! 26.4 食物消耗数据（`Foods.java` / `Consumables.java`）的单机实现：
//! 始终可食用物品、返还容器、食用后状态效果、清/去效果与紫颂果传送。

use crate::potion;

/// 一次食用触发的状态效果：`id`（无命名空间）、持续刻数、0 起始等级与触发百分比。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FoodEffect {
    pub id: &'static str,
    pub duration: i32,
    pub amplifier: i32,
    pub chance: u32,
}

const fn fx(id: &'static str, duration: i32, amplifier: i32, chance: u32) -> FoodEffect {
    FoodEffect { id, duration, amplifier, chance }
}

const CHICKEN: &[FoodEffect] = &[fx("hunger", 600, 0, 30)];
const ENCHANTED_GOLDEN_APPLE: &[FoodEffect] = &[
    fx("regeneration", 400, 1, 100),
    fx("resistance", 6000, 0, 100),
    fx("fire_resistance", 6000, 0, 100),
    fx("absorption", 2400, 3, 100),
];
const GOLDEN_APPLE: &[FoodEffect] = &[fx("regeneration", 100, 1, 100), fx("absorption", 2400, 0, 100)];
const POISONOUS_POTATO: &[FoodEffect] = &[fx("poison", 100, 0, 60)];
const PUFFERFISH: &[FoodEffect] = &[fx("poison", 1200, 1, 100), fx("hunger", 300, 2, 100), fx("nausea", 300, 0, 100)];
const ROTTEN_FLESH: &[FoodEffect] = &[fx("hunger", 600, 0, 80)];
const SPIDER_EYE: &[FoodEffect] = &[fx("poison", 100, 0, 100)];

/// `FoodProperties.alwaysEdible()` 与可清效果的饮品（牛奶桶不是食物）。
pub fn always_edible(item: &str) -> bool {
    matches!(
        short(item),
        "chorus_fruit" | "enchanted_golden_apple" | "golden_apple" | "honey_bottle"
            | "suspicious_stew" | "milk_bucket"
    )
}

/// 食用后 `usingConvertsTo` 返还的容器。
pub fn container(item: &str) -> Option<&'static str> {
    match short(item) {
        "beetroot_soup" | "mushroom_stew" | "rabbit_stew" | "suspicious_stew" => Some("minecraft:bowl"),
        "honey_bottle" => Some("minecraft:glass_bottle"),
        "milk_bucket" => Some("minecraft:bucket"),
        _ => None,
    }
}

/// 牛奶桶的 `ClearAllStatusEffectsConsumeEffect`。
pub fn clears_effects(item: &str) -> bool {
    short(item) == "milk_bucket"
}

/// 蜂蜜瓶的 `RemoveStatusEffectsConsumeEffect(POISON)`。
pub fn removes_effect(item: &str) -> Option<&'static str> {
    if short(item) == "honey_bottle" { Some("minecraft:poison") } else { None }
}

/// 紫颂果的 `TeleportRandomlyConsumeEffect`（简化为随机落点，见引擎）。
pub fn teleports(item: &str) -> bool {
    short(item) == "chorus_fruit"
}

/// 食用后必定或按概率触发的状态效果表（26.4 `Consumables`）。
pub fn effects(item: &str) -> &'static [FoodEffect] {
    match short(item) {
        "chicken" => CHICKEN,
        "enchanted_golden_apple" => ENCHANTED_GOLDEN_APPLE,
        "golden_apple" => GOLDEN_APPLE,
        "poisonous_potato" => POISONOUS_POTATO,
        "pufferfish" => PUFFERFISH,
        "rotten_flesh" => ROTTEN_FLESH,
        "spider_eye" => SPIDER_EYE,
        _ => &[],
    }
}

/// 单机可食用：26.4 食物表内的物品，或没有饥饿值但可饮用的牛奶桶。
pub fn is_consumable(item: &str) -> bool {
    crate::craft::food_nutrition(item).is_some() || short(item) == "milk_bucket"
}

/// 推进食物随机规则（新效果触发概率）；与单机其它随机数一样使用 LCG 高位。
pub fn next_random(rng: &mut u64) -> u64 {
    *rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    *rng >> 33
}

/// 应用一次食用效果（牛奶清空、蜂蜜解毒、按概率应用状态效果）。返回是否清空了全部效果。
pub fn apply(item: &str, active: &mut Vec<(String, i32, i32)>, rng: &mut u64) -> bool {
    let cleared = clears_effects(item);
    if cleared {
        active.clear();
    }
    if let Some(remove) = removes_effect(item) {
        active.retain(|(id, _, _)| id != remove);
    }
    for effect in effects(item) {
        if effect.chance >= 100 || (next_random(rng) % 100) < effect.chance as u64 {
            potion::apply(active, effect.id, effect.amplifier, effect.duration);
        }
    }
    cleared
}

fn short(item: &str) -> &str {
    item.strip_prefix("minecraft:").unwrap_or(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consumable_tables_follow_26_4_consumables() {
        assert!(always_edible("minecraft:golden_apple"));
        assert!(always_edible("minecraft:milk_bucket"));
        assert!(!always_edible("minecraft:bread"));
        assert_eq!(container("minecraft:mushroom_stew"), Some("minecraft:bowl"));
        assert_eq!(container("minecraft:beetroot_soup"), Some("minecraft:bowl"));
        assert_eq!(container("minecraft:honey_bottle"), Some("minecraft:glass_bottle"));
        assert_eq!(container("minecraft:milk_bucket"), Some("minecraft:bucket"));
        assert_eq!(container("minecraft:apple"), None);
        assert!(is_consumable("minecraft:milk_bucket"));
        assert!(!is_consumable("minecraft:bucket"));
        assert!(clears_effects("minecraft:milk_bucket"));
        assert_eq!(removes_effect("minecraft:honey_bottle"), Some("minecraft:poison"));
        assert!(teleports("minecraft:chorus_fruit"));
        assert_eq!(effects("minecraft:bread"), &[]);
        assert_eq!(effects("minecraft:golden_apple"), GOLDEN_APPLE);
        assert_eq!(effects("minecraft:enchanted_golden_apple"), ENCHANTED_GOLDEN_APPLE);
        assert_eq!(effects("minecraft:chicken"), CHICKEN);
        assert_eq!(effects("minecraft:rotten_flesh"), ROTTEN_FLESH);
        assert_eq!(effects("minecraft:poisonous_potato"), POISONOUS_POTATO);
        assert_eq!(effects("minecraft:spider_eye"), SPIDER_EYE);
        assert_eq!(effects("minecraft:pufferfish"), PUFFERFISH);
    }

    #[test]
    fn apply_rolls_chances_and_milk_and_honey_clean_effects() {
        let mut active = Vec::new();
        let mut rng = 0x1234u64;
        assert!(!apply("minecraft:golden_apple", &mut active, &mut rng));
        assert_eq!(potion::amplifier(&active, "regeneration"), Some(1));
        assert_eq!(potion::amplifier(&active, "absorption"), Some(0));
        assert_eq!(potion::amplifier(&active, "poison"), None);

        potion::apply(&mut active, "poison", 0, 100);
        potion::apply(&mut active, "speed", 0, 100);
        assert!(!apply("minecraft:honey_bottle", &mut active, &mut rng));
        assert_eq!(potion::amplifier(&active, "poison"), None);
        assert_eq!(potion::amplifier(&active, "speed"), Some(0));

        assert!(apply("minecraft:milk_bucket", &mut active, &mut rng));
        assert!(active.is_empty());

        // spider eye always applies poison; chicken only with a 30% roll.
        apply("minecraft:spider_eye", &mut active, &mut rng);
        assert_eq!(potion::amplifier(&active, "poison"), Some(0));
        let mut hits = 0;
        let mut rng = 7u64;
        for _ in 0..100 {
            let mut rolled = Vec::new();
            apply("minecraft:chicken", &mut rolled, &mut rng);
            if potion::amplifier(&rolled, "hunger").is_some() { hits += 1; }
        }
        assert!(hits > 10 && hits < 50, "chicken hunger hits: {hits}");
        let mut rng = 7u64;
        let mut hits = 0;
        for _ in 0..100 {
            let mut rolled = Vec::new();
            apply("minecraft:rotten_flesh", &mut rolled, &mut rng);
            if potion::amplifier(&rolled, "hunger").is_some() { hits += 1; }
        }
        assert!(hits > 60 && hits < 100, "rotten flesh hunger hits: {hits}");
    }
}
