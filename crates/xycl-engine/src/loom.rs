//! 26.4 loom banner patterns, dyes and pattern names for single-player.

/// A banner can carry at most six pattern layers (LoomMenu.MAX_PATTERN_LAYERS).
pub const MAX_PATTERN_LAYERS: usize = 6;

/// `banner_pattern/no_item_required` tag order (32 patterns available without a pattern item).
pub const NO_ITEM_REQUIRED: &[&str] = &[
    "square_bottom_left", "square_bottom_right", "square_top_left", "square_top_right",
    "stripe_bottom", "stripe_top", "stripe_left", "stripe_right", "stripe_center",
    "stripe_middle", "stripe_downright", "stripe_downleft", "small_stripes", "cross",
    "straight_cross", "triangle_bottom", "triangle_top", "triangles_bottom", "triangles_top",
    "diagonal_left", "diagonal_up_right", "diagonal_up_left", "diagonal_right", "circle",
    "rhombus", "half_vertical", "half_horizontal", "half_vertical_right",
    "half_horizontal_bottom", "border", "gradient", "gradient_up",
];

/// Pattern items (`*_banner_pattern`) and the single pattern each one provides.
pub const PATTERN_ITEMS: &[(&str, &str)] = &[
    ("minecraft:bordure_indented_banner_pattern", "curly_border"),
    ("minecraft:creeper_banner_pattern", "creeper"),
    ("minecraft:field_masoned_banner_pattern", "bricks"),
    ("minecraft:flow_banner_pattern", "flow"),
    ("minecraft:flower_banner_pattern", "flower"),
    ("minecraft:globe_banner_pattern", "globe"),
    ("minecraft:guster_banner_pattern", "guster"),
    ("minecraft:mojang_banner_pattern", "mojang"),
    ("minecraft:piglin_banner_pattern", "piglin"),
    ("minecraft:skull_banner_pattern", "skull"),
];

/// DyeColor ids 0..=15 (white, orange, magenta, light_blue, yellow, lime, pink, gray,
/// light_gray, cyan, purple, blue, brown, green, red, black).
pub const DYE_COLORS: &[&str] = &[
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// Selectable patterns for the pattern item in slot 2 (`None` = no item, so no-item-required tag).
pub fn selectable_patterns(pattern_item: Option<&str>) -> &'static [&'static str] {
    match pattern_item {
        None => NO_ITEM_REQUIRED,
        Some(item) => PATTERN_ITEMS
            .iter()
            .find(|(name, _)| *name == item)
            .map(|(_, pattern)| std::slice::from_ref(pattern))
            .unwrap_or(&[]),
    }
}

pub fn is_banner(item: &str) -> bool {
    item.strip_prefix("minecraft:")
        .and_then(|name| name.strip_suffix("_banner"))
        .map_or(false, |color| DYE_COLORS.contains(&color))
}

/// DyeColor id carried by a dye item.
pub fn dye_color(item: &str) -> Option<i32> {
    item.strip_prefix("minecraft:")
        .and_then(|name| name.strip_suffix("_dye"))
        .and_then(|color| DYE_COLORS.iter().position(|known| *known == color))
        .map(|index| index as i32)
}

pub fn is_pattern_item(item: &str) -> bool {
    PATTERN_ITEMS.iter().any(|(name, _)| *name == item)
}

/// 中文图案名（本地列表直接显示，不读取语言文件）。
pub fn pattern_title(pattern: &str) -> String {
    let title = match pattern {
        "base" => "底色",
        "border" => "边框",
        "bricks" => "砖纹",
        "circle" => "圆圈",
        "creeper" => "苦力怕",
        "cross" => "十字",
        "curly_border" => "波纹边",
        "diagonal_left" => "左斜",
        "diagonal_up_left" => "左上斜",
        "diagonal_up_right" => "右上斜",
        "diagonal_right" => "右斜",
        "flow" => "涡流",
        "flower" => "花朵",
        "globe" => "地球",
        "gradient" => "渐变",
        "gradient_up" => "向上渐变",
        "guster" => "风旋",
        "half_horizontal" => "上半横条",
        "half_horizontal_bottom" => "下半横条",
        "half_vertical" => "左半竖条",
        "half_vertical_right" => "右半竖条",
        "mojang" => "标志",
        "piglin" => "猪灵",
        "rhombus" => "菱形",
        "skull" => "头颅",
        "small_stripes" => "竖条纹",
        "square_bottom_left" => "左下角",
        "square_bottom_right" => "右下角",
        "square_top_left" => "左上角",
        "square_top_right" => "右上角",
        "straight_cross" => "正十字",
        "stripe_bottom" => "底横条",
        "stripe_center" => "中横条",
        "stripe_downleft" => "左斜条",
        "stripe_downright" => "右斜条",
        "stripe_left" => "左条",
        "stripe_middle" => "中条",
        "stripe_right" => "右条",
        "stripe_top" => "顶横条",
        "triangle_bottom" => "底部三角",
        "triangle_top" => "顶部三角",
        "triangles_bottom" => "底部锯齿",
        "triangles_top" => "顶部锯齿",
        other => other,
    };
    title.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loom_tables_follow_26_4_tags() {
        assert_eq!(NO_ITEM_REQUIRED.len(), 32);
        assert_eq!(NO_ITEM_REQUIRED[0], "square_bottom_left");
        assert_eq!(NO_ITEM_REQUIRED[31], "gradient_up");
        assert_eq!(PATTERN_ITEMS.len(), 10);
        assert_eq!(DYE_COLORS.len(), 16);
        assert_eq!(selectable_patterns(None), NO_ITEM_REQUIRED);
        assert_eq!(selectable_patterns(Some("minecraft:creeper_banner_pattern")), &["creeper"]);
        assert_eq!(selectable_patterns(Some("minecraft:field_masoned_banner_pattern")), &["bricks"]);
        assert!(selectable_patterns(Some("minecraft:dirt")).is_empty());
        assert!(is_banner("minecraft:white_banner"));
        assert!(is_banner("minecraft:red_banner"));
        assert!(!is_banner("minecraft:red_dye"));
        assert!(!is_banner("minecraft:banner"));
        assert_eq!(dye_color("minecraft:white_dye"), Some(0));
        assert_eq!(dye_color("minecraft:black_dye"), Some(15));
        assert_eq!(dye_color("minecraft:light_blue_dye"), Some(3));
        assert_eq!(dye_color("minecraft:white_banner"), None);
        assert!(is_pattern_item("minecraft:skull_banner_pattern"));
        assert!(!is_pattern_item("minecraft:skull"));
        assert_eq!(pattern_title("curly_border"), "波纹边");
        assert_eq!(pattern_title("unknown"), "unknown");
    }
}
