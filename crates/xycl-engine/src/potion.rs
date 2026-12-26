//! 26.4 potion definitions and effect state helpers for single-player.
//! Potion ids and effect timings mirror `net.minecraft.world.item.alchemy.Potions`.

/// Returns (effect id, duration ticks, amplifier) for a potion id such as `minecraft:long_strength`.
pub fn potion_effects(potion: &str) -> Vec<(&'static str, i32, i32)> {
    let name = potion.strip_prefix("minecraft:").unwrap_or(potion);
    let fx = |id: &'static str, duration: i32, amplifier: i32| (id, duration, amplifier);
    match name {
        "night_vision" => vec![fx("night_vision", 3600, 0)],
        "long_night_vision" => vec![fx("night_vision", 9600, 0)],
        "invisibility" => vec![fx("invisibility", 3600, 0)],
        "long_invisibility" => vec![fx("invisibility", 9600, 0)],
        "leaping" => vec![fx("jump_boost", 3600, 0)],
        "long_leaping" => vec![fx("jump_boost", 9600, 0)],
        "strong_leaping" => vec![fx("jump_boost", 1800, 1)],
        "fire_resistance" => vec![fx("fire_resistance", 3600, 0)],
        "long_fire_resistance" => vec![fx("fire_resistance", 9600, 0)],
        "swiftness" => vec![fx("speed", 3600, 0)],
        "long_swiftness" => vec![fx("speed", 9600, 0)],
        "strong_swiftness" => vec![fx("speed", 1800, 1)],
        "slowness" => vec![fx("slowness", 1800, 0)],
        "long_slowness" => vec![fx("slowness", 4800, 0)],
        "strong_slowness" => vec![fx("slowness", 400, 3)],
        "turtle_master" => vec![fx("slowness", 400, 3), fx("resistance", 400, 2)],
        "long_turtle_master" => vec![fx("slowness", 800, 3), fx("resistance", 800, 2)],
        "strong_turtle_master" => vec![fx("slowness", 400, 5), fx("resistance", 400, 3)],
        "water_breathing" => vec![fx("water_breathing", 3600, 0)],
        "long_water_breathing" => vec![fx("water_breathing", 9600, 0)],
        "healing" => vec![fx("instant_health", 1, 0)],
        "strong_healing" => vec![fx("instant_health", 1, 1)],
        "harming" => vec![fx("instant_damage", 1, 0)],
        "strong_harming" => vec![fx("instant_damage", 1, 1)],
        "poison" => vec![fx("poison", 900, 0)],
        "long_poison" => vec![fx("poison", 1800, 0)],
        "strong_poison" => vec![fx("poison", 432, 1)],
        "regeneration" => vec![fx("regeneration", 900, 0)],
        "long_regeneration" => vec![fx("regeneration", 1800, 0)],
        "strong_regeneration" => vec![fx("regeneration", 450, 1)],
        "strength" => vec![fx("strength", 3600, 0)],
        "long_strength" => vec![fx("strength", 9600, 0)],
        "strong_strength" => vec![fx("strength", 1800, 1)],
        "weakness" => vec![fx("weakness", 1800, 0)],
        "long_weakness" => vec![fx("weakness", 4800, 0)],
        "luck" => vec![fx("luck", 6000, 0)],
        "slow_falling" => vec![fx("slow_falling", 1800, 0)],
        "long_slow_falling" => vec![fx("slow_falling", 4800, 0)],
        "wind_charged" => vec![fx("wind_charged", 3600, 0)],
        "weaving" => vec![fx("weaving", 3600, 0)],
        "oozing" => vec![fx("oozing", 3600, 0)],
        "infested" => vec![fx("infested", 3600, 0)],
        "freezing" => vec![fx("freezing", 900, 0)],
        "long_freezing" => vec![fx("freezing", 1800, 0)],
        _ => Vec::new(),
    }
}

/// Chinese display title for a potion id (long_/strong_ variants share the base title).
pub fn potion_title(potion: &str) -> String {
    let name = potion.strip_prefix("minecraft:").unwrap_or(potion);
    let base = name.strip_prefix("long_").or_else(|| name.strip_prefix("strong_")).unwrap_or(name);
    let title = match base {
        "water" => "水瓶",
        "mundane" => "平凡药水",
        "thick" => "浓稠药水",
        "awkward" => "粗制药水",
        "night_vision" => "夜视药水",
        "invisibility" => "隐身药水",
        "leaping" => "跳跃提升药水",
        "fire_resistance" => "抗火药水",
        "swiftness" => "迅捷药水",
        "slowness" => "缓慢药水",
        "turtle_master" => "神龟药水",
        "water_breathing" => "水下呼吸药水",
        "healing" => "治疗药水",
        "harming" => "伤害药水",
        "poison" => "剧毒药水",
        "regeneration" => "再生药水",
        "strength" => "力量药水",
        "weakness" => "虚弱药水",
        "luck" => "幸运药水",
        "slow_falling" => "缓降药水",
        "wind_charged" => "蓄风药水",
        "weaving" => "织网药水",
        "oozing" => "渗浆药水",
        "infested" => "盘丝药水",
        "freezing" => "冰冻药水",
        _ => return base.to_string(),
    };
    title.to_string()
}

/// Adds or upgrades an active effect (stronger amplifier wins; equal amplifier keeps the longer duration).
pub fn apply(effects: &mut Vec<(String, i32, i32)>, id: &str, amplifier: i32, duration: i32) {
    if duration <= 0 { return; }
    let name = if id.starts_with("minecraft:") { id.to_string() } else { format!("minecraft:{id}") };
    if let Some(existing) = effects.iter_mut().find(|(n, _, _)| *n == name) {
        if amplifier > existing.1 || (amplifier == existing.1 && duration > existing.2) {
            existing.1 = amplifier;
            existing.2 = duration;
        }
    } else {
        effects.push((name, amplifier, duration));
        effects.sort_by(|a, b| a.0.cmp(&b.0));
    }
}

/// Decrements durations by `ticks` game ticks and drops expired effects.
pub fn tick(effects: &mut Vec<(String, i32, i32)>, ticks: i32) {
    if ticks <= 0 { return; }
    for fx in effects.iter_mut() { fx.2 -= ticks; }
    effects.retain(|fx| fx.2 > 0);
}

/// Amplifier of an effect (0-based); `None` when the effect is absent.
pub fn amplifier(effects: &[(String, i32, i32)], id: &str) -> Option<i32> {
    let name = if id.starts_with("minecraft:") { id.to_string() } else { format!("minecraft:{id}") };
    effects.iter().find(|(n, _, _)| *n == name).map(|(_, amp, _)| *amp)
}

/// Horizontal movement speed multiplier from speed/slowness.
pub fn movement_multiplier(effects: &[(String, i32, i32)]) -> f64 {
    let mut factor = 1.0f64;
    if let Some(amp) = amplifier(effects, "speed") { factor *= 1.0 + 0.2 * (amp as f64 + 1.0); }
    if let Some(amp) = amplifier(effects, "slowness") { factor *= (1.0 - 0.15 * (amp as f64 + 1.0)).max(0.0); }
    factor.clamp(0.05, 4.0)
}

/// Jump velocity multiplier from jump_boost.
pub fn jump_multiplier(effects: &[(String, i32, i32)]) -> f64 {
    match amplifier(effects, "jump_boost") {
        Some(amp) => (1.0 + 0.22 * (amp as f64 + 1.0)).min(3.0),
        None => 1.0,
    }
}

/// Incoming damage multiplier from resistance (20% per level, at most 80% reduction).
pub fn damage_multiplier(effects: &[(String, i32, i32)]) -> f64 {
    match amplifier(effects, "resistance") {
        Some(amp) => (1.0 - 0.2 * (amp as f64 + 1.0)).max(0.2),
        None => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn potion_effects_match_26_4_tables() {
        assert_eq!(potion_effects("minecraft:water"), Vec::new());
        assert_eq!(potion_effects("minecraft:strong_leaping"), vec![("jump_boost", 1800, 1)]);
        assert_eq!(potion_effects("minecraft:turtle_master"), vec![("slowness", 400, 3), ("resistance", 400, 2)]);
        assert_eq!(potion_effects("minecraft:long_freezing"), vec![("freezing", 1800, 0)]);
        assert_eq!(potion_title("minecraft:strong_swiftness"), "迅捷药水");
    }

    #[test]
    fn effects_merge_tick_and_scale_movement() {
        let mut fx = Vec::new();
        apply(&mut fx, "speed", 0, 200);
        apply(&mut fx, "speed", 1, 60);
        assert_eq!(amplifier(&fx, "speed"), Some(1));
        apply(&mut fx, "speed", 0, 1000);
        assert_eq!(fx[0].2, 60);
        apply(&mut fx, "slowness", 0, 60);
        assert!((movement_multiplier(&fx) - 1.4 * 0.85).abs() < 1e-9);
        assert!((jump_multiplier(&fx) - 1.0).abs() < 1e-9);
        apply(&mut fx, "jump_boost", 1, 110);
        assert!((jump_multiplier(&fx) - 1.44).abs() < 1e-9);
        apply(&mut fx, "resistance", 0, 110);
        assert!((damage_multiplier(&fx) - 0.8).abs() < 1e-9);
        tick(&mut fx, 60);
        assert!(amplifier(&fx, "speed").is_none());
        assert!(amplifier(&fx, "slowness").is_none());
        assert_eq!(amplifier(&fx, "jump_boost"), Some(1));
        tick(&mut fx, 50);
        assert!(fx.is_empty());
    }
}
