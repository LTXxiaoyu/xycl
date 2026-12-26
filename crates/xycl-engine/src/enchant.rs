// 26.4 enchantment registry data extracted from the game jar (data/minecraft/enchantment).
// clean-room: these are public protocol/content identifiers only.
pub const DEFAULT_SEED: u64 = 0x5EED_2640;

pub const REPLACEABLE: &[&str] = &[
    "minecraft:air",
    "minecraft:bubble_column",
    "minecraft:bush",
    "minecraft:cave_air",
    "minecraft:crimson_roots",
    "minecraft:dead_bush",
    "minecraft:fern",
    "minecraft:fire",
    "minecraft:glow_lichen",
    "minecraft:hanging_roots",
    "minecraft:large_fern",
    "minecraft:lava",
    "minecraft:leaf_litter",
    "minecraft:light",
    "minecraft:nether_sprouts",
    "minecraft:red_shrub",
    "minecraft:resin_clump",
    "minecraft:seagrass",
    "minecraft:short_dry_grass",
    "minecraft:short_grass",
    "minecraft:snow",
    "minecraft:soul_fire",
    "minecraft:structure_void",
    "minecraft:tall_dry_grass",
    "minecraft:tall_grass",
    "minecraft:tall_seagrass",
    "minecraft:vine",
    "minecraft:void_air",
    "minecraft:warped_roots",
    "minecraft:water",
];

pub struct EnchantDef {
    pub id: &'static str,
    pub weight: i32,
    pub max_level: i32,
    pub min_base: i32,
    pub min_per: i32,
    pub max_base: i32,
    pub max_per: i32,
    pub in_table: bool,
    pub supported: &'static [&'static str],
    pub primary: Option<&'static [&'static str]>,
    pub exclusive: &'static [&'static str],
}

const DEFS: &[EnchantDef] = &[
    EnchantDef { id: "minecraft:aqua_affinity", weight: 2, max_level: 1, min_base: 1, min_per: 0, max_base: 41, max_per: 0, in_table: true, supported: SET_0, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:bane_of_arthropods", weight: 5, max_level: 5, min_base: 5, min_per: 8, max_base: 25, max_per: 8, in_table: true, supported: SET_2, primary: Some(SET_3), exclusive: SET_4 },
    EnchantDef { id: "minecraft:binding_curse", weight: 1, max_level: 1, min_base: 25, min_per: 0, max_base: 50, max_per: 0, in_table: false, supported: SET_5, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:blast_protection", weight: 2, max_level: 4, min_base: 5, min_per: 8, max_base: 13, max_per: 8, in_table: true, supported: SET_6, primary: None, exclusive: SET_7 },
    EnchantDef { id: "minecraft:breach", weight: 2, max_level: 4, min_base: 15, min_per: 9, max_base: 65, max_per: 9, in_table: true, supported: SET_8, primary: None, exclusive: SET_4 },
    EnchantDef { id: "minecraft:channeling", weight: 1, max_level: 1, min_base: 25, min_per: 0, max_base: 50, max_per: 0, in_table: true, supported: SET_9, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:density", weight: 5, max_level: 5, min_base: 5, min_per: 8, max_base: 25, max_per: 8, in_table: true, supported: SET_8, primary: None, exclusive: SET_4 },
    EnchantDef { id: "minecraft:depth_strider", weight: 2, max_level: 3, min_base: 10, min_per: 10, max_base: 25, max_per: 10, in_table: true, supported: SET_10, primary: None, exclusive: SET_11 },
    EnchantDef { id: "minecraft:efficiency", weight: 10, max_level: 5, min_base: 1, min_per: 10, max_base: 51, max_per: 10, in_table: true, supported: SET_12, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:feather_falling", weight: 5, max_level: 4, min_base: 5, min_per: 6, max_base: 11, max_per: 6, in_table: true, supported: SET_10, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:fire_aspect", weight: 2, max_level: 2, min_base: 10, min_per: 20, max_base: 60, max_per: 20, in_table: true, supported: SET_13, primary: Some(SET_3), exclusive: SET_1 },
    EnchantDef { id: "minecraft:fire_protection", weight: 5, max_level: 4, min_base: 10, min_per: 8, max_base: 18, max_per: 8, in_table: true, supported: SET_6, primary: None, exclusive: SET_7 },
    EnchantDef { id: "minecraft:flame", weight: 2, max_level: 1, min_base: 20, min_per: 0, max_base: 50, max_per: 0, in_table: true, supported: SET_14, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:fortune", weight: 2, max_level: 3, min_base: 15, min_per: 9, max_base: 65, max_per: 9, in_table: true, supported: SET_15, primary: None, exclusive: SET_16 },
    EnchantDef { id: "minecraft:frost_walker", weight: 2, max_level: 2, min_base: 10, min_per: 10, max_base: 25, max_per: 10, in_table: false, supported: SET_10, primary: None, exclusive: SET_11 },
    EnchantDef { id: "minecraft:impaling", weight: 2, max_level: 5, min_base: 1, min_per: 8, max_base: 21, max_per: 8, in_table: true, supported: SET_9, primary: None, exclusive: SET_4 },
    EnchantDef { id: "minecraft:infinity", weight: 1, max_level: 1, min_base: 20, min_per: 0, max_base: 50, max_per: 0, in_table: true, supported: SET_14, primary: None, exclusive: SET_17 },
    EnchantDef { id: "minecraft:knockback", weight: 5, max_level: 2, min_base: 5, min_per: 20, max_base: 55, max_per: 20, in_table: true, supported: SET_3, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:looting", weight: 2, max_level: 3, min_base: 15, min_per: 9, max_base: 65, max_per: 9, in_table: true, supported: SET_3, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:loyalty", weight: 5, max_level: 3, min_base: 12, min_per: 7, max_base: 50, max_per: 0, in_table: true, supported: SET_9, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:luck_of_the_sea", weight: 2, max_level: 3, min_base: 15, min_per: 9, max_base: 65, max_per: 9, in_table: true, supported: SET_18, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:lunge", weight: 5, max_level: 3, min_base: 5, min_per: 8, max_base: 25, max_per: 8, in_table: true, supported: SET_19, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:lure", weight: 2, max_level: 3, min_base: 15, min_per: 9, max_base: 65, max_per: 9, in_table: true, supported: SET_18, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:mending", weight: 2, max_level: 1, min_base: 25, min_per: 25, max_base: 75, max_per: 25, in_table: false, supported: SET_20, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:multishot", weight: 2, max_level: 1, min_base: 20, min_per: 0, max_base: 50, max_per: 0, in_table: true, supported: SET_21, primary: None, exclusive: SET_22 },
    EnchantDef { id: "minecraft:piercing", weight: 10, max_level: 4, min_base: 1, min_per: 10, max_base: 50, max_per: 0, in_table: true, supported: SET_21, primary: None, exclusive: SET_22 },
    EnchantDef { id: "minecraft:power", weight: 10, max_level: 5, min_base: 1, min_per: 10, max_base: 16, max_per: 10, in_table: true, supported: SET_14, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:projectile_protection", weight: 5, max_level: 4, min_base: 3, min_per: 6, max_base: 9, max_per: 6, in_table: true, supported: SET_6, primary: None, exclusive: SET_7 },
    EnchantDef { id: "minecraft:protection", weight: 10, max_level: 4, min_base: 1, min_per: 11, max_base: 12, max_per: 11, in_table: true, supported: SET_6, primary: None, exclusive: SET_7 },
    EnchantDef { id: "minecraft:punch", weight: 2, max_level: 2, min_base: 12, min_per: 20, max_base: 37, max_per: 20, in_table: true, supported: SET_14, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:quick_charge", weight: 5, max_level: 3, min_base: 12, min_per: 20, max_base: 50, max_per: 0, in_table: true, supported: SET_21, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:respiration", weight: 2, max_level: 3, min_base: 10, min_per: 10, max_base: 40, max_per: 10, in_table: true, supported: SET_0, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:riptide", weight: 2, max_level: 3, min_base: 17, min_per: 7, max_base: 50, max_per: 0, in_table: true, supported: SET_9, primary: None, exclusive: SET_23 },
    EnchantDef { id: "minecraft:sharpness", weight: 10, max_level: 5, min_base: 1, min_per: 11, max_base: 21, max_per: 11, in_table: true, supported: SET_24, primary: Some(SET_3), exclusive: SET_4 },
    EnchantDef { id: "minecraft:silk_touch", weight: 1, max_level: 1, min_base: 15, min_per: 0, max_base: 65, max_per: 0, in_table: true, supported: SET_15, primary: None, exclusive: SET_16 },
    EnchantDef { id: "minecraft:smite", weight: 5, max_level: 5, min_base: 5, min_per: 8, max_base: 25, max_per: 8, in_table: true, supported: SET_2, primary: Some(SET_3), exclusive: SET_4 },
    EnchantDef { id: "minecraft:soul_speed", weight: 1, max_level: 3, min_base: 10, min_per: 10, max_base: 25, max_per: 10, in_table: false, supported: SET_10, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:sweeping_edge", weight: 2, max_level: 3, min_base: 5, min_per: 9, max_base: 20, max_per: 9, in_table: true, supported: SET_25, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:swift_sneak", weight: 1, max_level: 3, min_base: 25, min_per: 25, max_base: 75, max_per: 25, in_table: false, supported: SET_26, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:thorns", weight: 1, max_level: 3, min_base: 10, min_per: 20, max_base: 60, max_per: 20, in_table: true, supported: SET_6, primary: Some(SET_27), exclusive: SET_1 },
    EnchantDef { id: "minecraft:unbreaking", weight: 5, max_level: 3, min_base: 5, min_per: 8, max_base: 55, max_per: 8, in_table: true, supported: SET_20, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:vanishing_curse", weight: 1, max_level: 1, min_base: 25, min_per: 0, max_base: 50, max_per: 0, in_table: false, supported: SET_28, primary: None, exclusive: SET_1 },
    EnchantDef { id: "minecraft:wind_burst", weight: 2, max_level: 3, min_base: 15, min_per: 9, max_base: 65, max_per: 9, in_table: false, supported: SET_8, primary: None, exclusive: SET_1 },
];

const SET_0: &[&str] = &[
    "minecraft:chainmail_helmet",
    "minecraft:copper_helmet",
    "minecraft:diamond_helmet",
    "minecraft:golden_helmet",
    "minecraft:iron_helmet",
    "minecraft:leather_helmet",
    "minecraft:netherite_helmet",
    "minecraft:turtle_helmet",
];
const SET_1: &[&str] = &[
];
const SET_2: &[&str] = &[
    "minecraft:copper_axe",
    "minecraft:copper_spear",
    "minecraft:copper_sword",
    "minecraft:diamond_axe",
    "minecraft:diamond_spear",
    "minecraft:diamond_sword",
    "minecraft:golden_axe",
    "minecraft:golden_spear",
    "minecraft:golden_sword",
    "minecraft:iron_axe",
    "minecraft:iron_spear",
    "minecraft:iron_sword",
    "minecraft:mace",
    "minecraft:netherite_axe",
    "minecraft:netherite_spear",
    "minecraft:netherite_sword",
    "minecraft:stone_axe",
    "minecraft:stone_spear",
    "minecraft:stone_sword",
    "minecraft:wooden_axe",
    "minecraft:wooden_spear",
    "minecraft:wooden_sword",
];
const SET_3: &[&str] = &[
    "minecraft:copper_spear",
    "minecraft:copper_sword",
    "minecraft:diamond_spear",
    "minecraft:diamond_sword",
    "minecraft:golden_spear",
    "minecraft:golden_sword",
    "minecraft:iron_spear",
    "minecraft:iron_sword",
    "minecraft:netherite_spear",
    "minecraft:netherite_sword",
    "minecraft:stone_spear",
    "minecraft:stone_sword",
    "minecraft:wooden_spear",
    "minecraft:wooden_sword",
];
const SET_4: &[&str] = &[
    "minecraft:bane_of_arthropods",
    "minecraft:breach",
    "minecraft:density",
    "minecraft:impaling",
    "minecraft:sharpness",
    "minecraft:smite",
];
const SET_5: &[&str] = &[
    "minecraft:carved_pumpkin",
    "minecraft:chainmail_boots",
    "minecraft:chainmail_chestplate",
    "minecraft:chainmail_helmet",
    "minecraft:chainmail_leggings",
    "minecraft:copper_boots",
    "minecraft:copper_chestplate",
    "minecraft:copper_helmet",
    "minecraft:copper_leggings",
    "minecraft:creeper_head",
    "minecraft:diamond_boots",
    "minecraft:diamond_chestplate",
    "minecraft:diamond_helmet",
    "minecraft:diamond_leggings",
    "minecraft:dragon_head",
    "minecraft:elytra",
    "minecraft:golden_boots",
    "minecraft:golden_chestplate",
    "minecraft:golden_helmet",
    "minecraft:golden_leggings",
    "minecraft:iron_boots",
    "minecraft:iron_chestplate",
    "minecraft:iron_helmet",
    "minecraft:iron_leggings",
    "minecraft:leather_boots",
    "minecraft:leather_chestplate",
    "minecraft:leather_helmet",
    "minecraft:leather_leggings",
    "minecraft:netherite_boots",
    "minecraft:netherite_chestplate",
    "minecraft:netherite_helmet",
    "minecraft:netherite_leggings",
    "minecraft:piglin_head",
    "minecraft:player_head",
    "minecraft:skeleton_skull",
    "minecraft:turtle_helmet",
    "minecraft:wither_skeleton_skull",
    "minecraft:zombie_head",
];
const SET_6: &[&str] = &[
    "minecraft:chainmail_boots",
    "minecraft:chainmail_chestplate",
    "minecraft:chainmail_helmet",
    "minecraft:chainmail_leggings",
    "minecraft:copper_boots",
    "minecraft:copper_chestplate",
    "minecraft:copper_helmet",
    "minecraft:copper_leggings",
    "minecraft:diamond_boots",
    "minecraft:diamond_chestplate",
    "minecraft:diamond_helmet",
    "minecraft:diamond_leggings",
    "minecraft:golden_boots",
    "minecraft:golden_chestplate",
    "minecraft:golden_helmet",
    "minecraft:golden_leggings",
    "minecraft:iron_boots",
    "minecraft:iron_chestplate",
    "minecraft:iron_helmet",
    "minecraft:iron_leggings",
    "minecraft:leather_boots",
    "minecraft:leather_chestplate",
    "minecraft:leather_helmet",
    "minecraft:leather_leggings",
    "minecraft:netherite_boots",
    "minecraft:netherite_chestplate",
    "minecraft:netherite_helmet",
    "minecraft:netherite_leggings",
    "minecraft:turtle_helmet",
];
const SET_7: &[&str] = &[
    "minecraft:blast_protection",
    "minecraft:fire_protection",
    "minecraft:projectile_protection",
    "minecraft:protection",
];
const SET_8: &[&str] = &[
    "minecraft:mace",
];
const SET_9: &[&str] = &[
    "minecraft:trident",
];
const SET_10: &[&str] = &[
    "minecraft:chainmail_boots",
    "minecraft:copper_boots",
    "minecraft:diamond_boots",
    "minecraft:golden_boots",
    "minecraft:iron_boots",
    "minecraft:leather_boots",
    "minecraft:netherite_boots",
];
const SET_11: &[&str] = &[
    "minecraft:depth_strider",
    "minecraft:frost_walker",
];
const SET_12: &[&str] = &[
    "minecraft:copper_axe",
    "minecraft:copper_hoe",
    "minecraft:copper_pickaxe",
    "minecraft:copper_shovel",
    "minecraft:diamond_axe",
    "minecraft:diamond_hoe",
    "minecraft:diamond_pickaxe",
    "minecraft:diamond_shovel",
    "minecraft:golden_axe",
    "minecraft:golden_hoe",
    "minecraft:golden_pickaxe",
    "minecraft:golden_shovel",
    "minecraft:iron_axe",
    "minecraft:iron_hoe",
    "minecraft:iron_pickaxe",
    "minecraft:iron_shovel",
    "minecraft:netherite_axe",
    "minecraft:netherite_hoe",
    "minecraft:netherite_pickaxe",
    "minecraft:netherite_shovel",
    "minecraft:shears",
    "minecraft:stone_axe",
    "minecraft:stone_hoe",
    "minecraft:stone_pickaxe",
    "minecraft:stone_shovel",
    "minecraft:wooden_axe",
    "minecraft:wooden_hoe",
    "minecraft:wooden_pickaxe",
    "minecraft:wooden_shovel",
];
const SET_13: &[&str] = &[
    "minecraft:copper_spear",
    "minecraft:copper_sword",
    "minecraft:diamond_spear",
    "minecraft:diamond_sword",
    "minecraft:golden_spear",
    "minecraft:golden_sword",
    "minecraft:iron_spear",
    "minecraft:iron_sword",
    "minecraft:mace",
    "minecraft:netherite_spear",
    "minecraft:netherite_sword",
    "minecraft:stone_spear",
    "minecraft:stone_sword",
    "minecraft:wooden_spear",
    "minecraft:wooden_sword",
];
const SET_14: &[&str] = &[
    "minecraft:bow",
];
const SET_15: &[&str] = &[
    "minecraft:copper_axe",
    "minecraft:copper_hoe",
    "minecraft:copper_pickaxe",
    "minecraft:copper_shovel",
    "minecraft:diamond_axe",
    "minecraft:diamond_hoe",
    "minecraft:diamond_pickaxe",
    "minecraft:diamond_shovel",
    "minecraft:golden_axe",
    "minecraft:golden_hoe",
    "minecraft:golden_pickaxe",
    "minecraft:golden_shovel",
    "minecraft:iron_axe",
    "minecraft:iron_hoe",
    "minecraft:iron_pickaxe",
    "minecraft:iron_shovel",
    "minecraft:netherite_axe",
    "minecraft:netherite_hoe",
    "minecraft:netherite_pickaxe",
    "minecraft:netherite_shovel",
    "minecraft:stone_axe",
    "minecraft:stone_hoe",
    "minecraft:stone_pickaxe",
    "minecraft:stone_shovel",
    "minecraft:wooden_axe",
    "minecraft:wooden_hoe",
    "minecraft:wooden_pickaxe",
    "minecraft:wooden_shovel",
];
const SET_16: &[&str] = &[
    "minecraft:fortune",
    "minecraft:silk_touch",
];
const SET_17: &[&str] = &[
    "minecraft:infinity",
    "minecraft:mending",
];
const SET_18: &[&str] = &[
    "minecraft:fishing_rod",
];
const SET_19: &[&str] = &[
    "minecraft:copper_spear",
    "minecraft:diamond_spear",
    "minecraft:golden_spear",
    "minecraft:iron_spear",
    "minecraft:netherite_spear",
    "minecraft:stone_spear",
    "minecraft:wooden_spear",
];
const SET_20: &[&str] = &[
    "minecraft:bow",
    "minecraft:brush",
    "minecraft:carrot_on_a_stick",
    "minecraft:chainmail_boots",
    "minecraft:chainmail_chestplate",
    "minecraft:chainmail_helmet",
    "minecraft:chainmail_leggings",
    "minecraft:copper_axe",
    "minecraft:copper_boots",
    "minecraft:copper_chestplate",
    "minecraft:copper_helmet",
    "minecraft:copper_hoe",
    "minecraft:copper_leggings",
    "minecraft:copper_pickaxe",
    "minecraft:copper_shovel",
    "minecraft:copper_spear",
    "minecraft:copper_sword",
    "minecraft:crossbow",
    "minecraft:diamond_axe",
    "minecraft:diamond_boots",
    "minecraft:diamond_chestplate",
    "minecraft:diamond_helmet",
    "minecraft:diamond_hoe",
    "minecraft:diamond_leggings",
    "minecraft:diamond_pickaxe",
    "minecraft:diamond_shovel",
    "minecraft:diamond_spear",
    "minecraft:diamond_sword",
    "minecraft:elytra",
    "minecraft:fishing_rod",
    "minecraft:flint_and_steel",
    "minecraft:golden_axe",
    "minecraft:golden_boots",
    "minecraft:golden_chestplate",
    "minecraft:golden_helmet",
    "minecraft:golden_hoe",
    "minecraft:golden_leggings",
    "minecraft:golden_pickaxe",
    "minecraft:golden_shovel",
    "minecraft:golden_spear",
    "minecraft:golden_sword",
    "minecraft:iron_axe",
    "minecraft:iron_boots",
    "minecraft:iron_chestplate",
    "minecraft:iron_helmet",
    "minecraft:iron_hoe",
    "minecraft:iron_leggings",
    "minecraft:iron_pickaxe",
    "minecraft:iron_shovel",
    "minecraft:iron_spear",
    "minecraft:iron_sword",
    "minecraft:leather_boots",
    "minecraft:leather_chestplate",
    "minecraft:leather_helmet",
    "minecraft:leather_leggings",
    "minecraft:mace",
    "minecraft:netherite_axe",
    "minecraft:netherite_boots",
    "minecraft:netherite_chestplate",
    "minecraft:netherite_helmet",
    "minecraft:netherite_hoe",
    "minecraft:netherite_leggings",
    "minecraft:netherite_pickaxe",
    "minecraft:netherite_shovel",
    "minecraft:netherite_spear",
    "minecraft:netherite_sword",
    "minecraft:shears",
    "minecraft:shield",
    "minecraft:stone_axe",
    "minecraft:stone_hoe",
    "minecraft:stone_pickaxe",
    "minecraft:stone_shovel",
    "minecraft:stone_spear",
    "minecraft:stone_sword",
    "minecraft:trident",
    "minecraft:turtle_helmet",
    "minecraft:warped_fungus_on_a_stick",
    "minecraft:wooden_axe",
    "minecraft:wooden_hoe",
    "minecraft:wooden_pickaxe",
    "minecraft:wooden_shovel",
    "minecraft:wooden_spear",
    "minecraft:wooden_sword",
];
const SET_21: &[&str] = &[
    "minecraft:crossbow",
];
const SET_22: &[&str] = &[
    "minecraft:multishot",
    "minecraft:piercing",
];
const SET_23: &[&str] = &[
    "minecraft:channeling",
    "minecraft:loyalty",
];
const SET_24: &[&str] = &[
    "minecraft:copper_axe",
    "minecraft:copper_spear",
    "minecraft:copper_sword",
    "minecraft:diamond_axe",
    "minecraft:diamond_spear",
    "minecraft:diamond_sword",
    "minecraft:golden_axe",
    "minecraft:golden_spear",
    "minecraft:golden_sword",
    "minecraft:iron_axe",
    "minecraft:iron_spear",
    "minecraft:iron_sword",
    "minecraft:netherite_axe",
    "minecraft:netherite_spear",
    "minecraft:netherite_sword",
    "minecraft:stone_axe",
    "minecraft:stone_spear",
    "minecraft:stone_sword",
    "minecraft:wooden_axe",
    "minecraft:wooden_spear",
    "minecraft:wooden_sword",
];
const SET_25: &[&str] = &[
    "minecraft:copper_sword",
    "minecraft:diamond_sword",
    "minecraft:golden_sword",
    "minecraft:iron_sword",
    "minecraft:netherite_sword",
    "minecraft:stone_sword",
    "minecraft:wooden_sword",
];
const SET_26: &[&str] = &[
    "minecraft:chainmail_leggings",
    "minecraft:copper_leggings",
    "minecraft:diamond_leggings",
    "minecraft:golden_leggings",
    "minecraft:iron_leggings",
    "minecraft:leather_leggings",
    "minecraft:netherite_leggings",
];
const SET_27: &[&str] = &[
    "minecraft:chainmail_chestplate",
    "minecraft:copper_chestplate",
    "minecraft:diamond_chestplate",
    "minecraft:golden_chestplate",
    "minecraft:iron_chestplate",
    "minecraft:leather_chestplate",
    "minecraft:netherite_chestplate",
];
const SET_28: &[&str] = &[
    "minecraft:bow",
    "minecraft:brush",
    "minecraft:carrot_on_a_stick",
    "minecraft:carved_pumpkin",
    "minecraft:chainmail_boots",
    "minecraft:chainmail_chestplate",
    "minecraft:chainmail_helmet",
    "minecraft:chainmail_leggings",
    "minecraft:compass",
    "minecraft:copper_axe",
    "minecraft:copper_boots",
    "minecraft:copper_chestplate",
    "minecraft:copper_helmet",
    "minecraft:copper_hoe",
    "minecraft:copper_leggings",
    "minecraft:copper_pickaxe",
    "minecraft:copper_shovel",
    "minecraft:copper_spear",
    "minecraft:copper_sword",
    "minecraft:creeper_head",
    "minecraft:crossbow",
    "minecraft:diamond_axe",
    "minecraft:diamond_boots",
    "minecraft:diamond_chestplate",
    "minecraft:diamond_helmet",
    "minecraft:diamond_hoe",
    "minecraft:diamond_leggings",
    "minecraft:diamond_pickaxe",
    "minecraft:diamond_shovel",
    "minecraft:diamond_spear",
    "minecraft:diamond_sword",
    "minecraft:dragon_head",
    "minecraft:elytra",
    "minecraft:fishing_rod",
    "minecraft:flint_and_steel",
    "minecraft:golden_axe",
    "minecraft:golden_boots",
    "minecraft:golden_chestplate",
    "minecraft:golden_helmet",
    "minecraft:golden_hoe",
    "minecraft:golden_leggings",
    "minecraft:golden_pickaxe",
    "minecraft:golden_shovel",
    "minecraft:golden_spear",
    "minecraft:golden_sword",
    "minecraft:iron_axe",
    "minecraft:iron_boots",
    "minecraft:iron_chestplate",
    "minecraft:iron_helmet",
    "minecraft:iron_hoe",
    "minecraft:iron_leggings",
    "minecraft:iron_pickaxe",
    "minecraft:iron_shovel",
    "minecraft:iron_spear",
    "minecraft:iron_sword",
    "minecraft:leather_boots",
    "minecraft:leather_chestplate",
    "minecraft:leather_helmet",
    "minecraft:leather_leggings",
    "minecraft:mace",
    "minecraft:netherite_axe",
    "minecraft:netherite_boots",
    "minecraft:netherite_chestplate",
    "minecraft:netherite_helmet",
    "minecraft:netherite_hoe",
    "minecraft:netherite_leggings",
    "minecraft:netherite_pickaxe",
    "minecraft:netherite_shovel",
    "minecraft:netherite_spear",
    "minecraft:netherite_sword",
    "minecraft:piglin_head",
    "minecraft:player_head",
    "minecraft:shears",
    "minecraft:shield",
    "minecraft:skeleton_skull",
    "minecraft:stone_axe",
    "minecraft:stone_hoe",
    "minecraft:stone_pickaxe",
    "minecraft:stone_shovel",
    "minecraft:stone_spear",
    "minecraft:stone_sword",
    "minecraft:trident",
    "minecraft:turtle_helmet",
    "minecraft:warped_fungus_on_a_stick",
    "minecraft:wither_skeleton_skull",
    "minecraft:wooden_axe",
    "minecraft:wooden_hoe",
    "minecraft:wooden_pickaxe",
    "minecraft:wooden_shovel",
    "minecraft:wooden_spear",
    "minecraft:wooden_sword",
    "minecraft:zombie_head",
];

pub fn find(id: &str) -> Option<&'static EnchantDef> {
    DEFS.iter().find(|d| d.id == id)
}

/// 全部 26.4 附魔 id（供本地命令补全）。
pub fn ids() -> impl Iterator<Item = &'static str> {
    DEFS.iter().map(|d| d.id)
}

/// 26.4 Enchantment.canEnchant(ItemStack): 物品在 supported_items 中。
pub fn can_enchant_item(id: &str, item: &str) -> bool {
    find(id).map_or(false, |d| d.supported.contains(&item))
}

/// 26.4 Enchantment.areCompatible(holder, other): 不同附魔且互不在 exclusive_set 中。
pub fn compatible(a: &str, b: &str) -> bool {
    match (find(a), find(b)) {
        (Some(x), Some(y)) => are_compatible(x, y),
        _ => false,
    }
}

/// 26.4 Enchantment.getMaxLevel()。
pub fn max_level(id: &str) -> Option<i32> {
    find(id).map(|d| d.max_level)
}

pub fn is_replaceable(name: &str) -> bool {
    REPLACEABLE.contains(&name)
}

/// 26.4 ItemStack.isEnchantable(): 物品带 ENCHANTABLE 组件（按材质附魔能力）且还没有附魔。
pub fn is_enchantable(item: &str, enchantments: &[(String, i32)]) -> bool {
    enchantments.is_empty() && item_enchantability(item).is_some()
}

/// 26.4 Item 的 ENCHANTABLE 组件值（Items.java 中 tool/armor/handItem 自动设置的材质附魔能力）。
pub fn item_enchantability(item: &str) -> Option<i32> {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    const TOOLS: [(&str, i32); 7] = [("wooden", 15), ("stone", 5), ("copper", 13), ("iron", 14), ("diamond", 10), ("golden", 22), ("netherite", 15)];
    for (mat, value) in TOOLS {
        for tool in ["sword", "axe", "pickaxe", "shovel", "hoe", "spear"] {
            if short == format!("{mat}_{tool}") { return Some(value); }
        }
    }
    const ARMORS: [(&str, i32); 8] = [("leather", 15), ("copper", 8), ("chainmail", 12), ("iron", 9), ("golden", 25), ("diamond", 10), ("turtle", 9), ("netherite", 15)];
    for (mat, value) in ARMORS {
        for piece in ["helmet", "chestplate", "leggings", "boots"] {
            if short == format!("{mat}_{piece}") { return Some(value); }
        }
    }
    match short {
        "bow" | "book" | "fishing_rod" | "crossbow" | "trident" => Some(1),
        "mace" => Some(15),
        _ => None,
    }
}

/// 26.4 使用 Java RandomSource 的 48 位 LCG；同种子生成同结果（单机卷轴与服务器无关）。
pub struct EnchantRng {
    seed: u64,
}

impl EnchantRng {
    pub fn new(seed: u64) -> Self {
        Self { seed: (seed ^ 0x5DEECE66D) & ((1u64 << 48) - 1) }
    }

    fn next_bits(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1u64 << 48) - 1);
        (self.seed >> (48 - bits)) as i32
    }

    /// Java Random.nextInt(bound)（bound > 0）。
    pub fn next_int(&mut self, bound: i32) -> i32 {
        if bound <= 0 { return 0; }
        let bound = bound as u64;
        let bits = self.next_bits(31) as u64;
        let mut val = bits % bound;
        while bits - val + (bound - 1) >= (1u64 << 31) {
            let bits = self.next_bits(31) as u64;
            val = bits % bound;
        }
        val as i32
    }

    /// Java Random.nextFloat()（24 位精度，[0,1)）。
    pub fn next_f32(&mut self) -> f32 {
        (self.next_bits(24) as f32) / 16_777_216.0
    }
}

/// 26.4 EnchantmentHelper.getEnchantmentCost（slot 0..=2）。
pub fn offer_cost(rand: &mut EnchantRng, slot: usize, bookshelves: i32) -> i32 {
    let b = bookshelves.clamp(0, 15);
    let selected = rand.next_int(8) + 1 + (b >> 1) + rand.next_int(b + 1);
    match slot {
        0 => (selected / 3).max(1),
        1 => selected * 2 / 3 + 1,
        _ => selected.max(b * 2),
    }
}

/// 按附魔种子与书架数量生成三个栏位的等级花费；无效栏位为 0。
pub fn roll_offers(seed: u64, enchantability: i32, bookshelves: i32) -> [i32; 3] {
    if enchantability <= 0 { return [0; 3]; }
    let mut rand = EnchantRng::new(seed);
    let mut costs = [0i32; 3];
    for i in 0..3 {
        let cost = offer_cost(&mut rand, i, bookshelves);
        costs[i] = if cost >= i as i32 + 1 { cost } else { 0 };
    }
    costs
}

fn level_in_window(def: &EnchantDef, level: i32) -> bool {
    let lo = def.min_base + def.min_per * (level - 1);
    let hi = def.max_base + def.max_per * (level - 1);
    lo <= hi
}

fn supports_item(def: &EnchantDef, item: &str, is_book: bool) -> bool {
    if is_book { return true; }
    if !def.supported.contains(&item) { return false; }
    match def.primary {
        None => true,
        Some(primary) => primary.contains(&item),
    }
}

/// 用于给定等级花费的候选附魔（每个附魔取满足花费区间的最高等级）。
pub fn available(cost: i32, item: &str, is_book: bool) -> Vec<(&'static EnchantDef, i32)> {
    let mut out = Vec::new();
    for def in DEFS.iter().filter(|d| d.in_table && supports_item(d, item, is_book)) {
        for level in (1..=def.max_level).rev() {
            let lo = def.min_base + def.min_per * (level - 1);
            let hi = def.max_base + def.max_per * (level - 1);
            if cost >= lo && cost <= hi {
                out.push((def, level));
                break;
            }
        }
    }
    out
}

fn are_compatible(a: &EnchantDef, b: &EnchantDef) -> bool {
    a.id != b.id && !a.exclusive.contains(&b.id) && !b.exclusive.contains(&a.id)
}

fn weighted_pick(rand: &mut EnchantRng, list: &[(&'static EnchantDef, i32)]) -> Option<(&'static EnchantDef, i32)> {
    let total: i32 = list.iter().map(|(d, _)| d.weight).sum();
    if total <= 0 { return None; }
    let mut pick = rand.next_int(total);
    for (def, level) in list {
        pick -= def.weight;
        if pick < 0 { return Some((def, *level)); }
    }
    None
}

/// 26.4 EnchantmentHelper.selectEnchantment + EnchantmentMenu.getEnchantmentList。
/// slot 为栏位下标（0..=2），cost 为菜单里的等级花费；返回 (附魔 id, 等级)。
pub fn enchant_list(seed: u64, item: &str, slot: usize, cost: i32) -> Vec<(String, i32)> {
    let Some(ench) = item_enchantability(item) else { return Vec::new(); };
    let is_book = item == "minecraft:book";
    let mut rand = EnchantRng::new(seed.wrapping_add(slot as u64));
    let mut modified = cost + 1 + rand.next_int(ench / 4 + 1) + rand.next_int(ench / 4 + 1);
    let span = (rand.next_f32() + rand.next_f32() - 1.0) * 0.15;
    let rounded = (modified as f32 + modified as f32 * span).round() as i32;
    modified = rounded.max(1);
    let mut candidates = available(modified, item, is_book);
    let mut results: Vec<(String, i32)> = Vec::new();
    if !candidates.is_empty() {
        if let Some((def, level)) = weighted_pick(&mut rand, &candidates) { results.push((def.id.to_string(), level)); }
        while rand.next_int(50) <= modified {
            if let Some((last_id, _)) = results.last() {
                if let Some(last) = find(last_id) {
                    candidates.retain(|(def, _)| are_compatible(def, last));
                }
            }
            if candidates.is_empty() { break; }
            if let Some((def, level)) = weighted_pick(&mut rand, &candidates) { results.push((def.id.to_string(), level)); }
            modified /= 2;
        }
    }
    if is_book && results.len() > 1 {
        let idx = rand.next_int(results.len() as i32) as usize;
        results.remove(idx);
    }
    results
}

/// 附魔成功后重掷玩家附魔种子（原版 onEnchantmentPerformed 用 random.nextInt()；这里由旧种子和栏位确定）。
pub fn next_seed(current: u64, slot: usize, cost: i32) -> u64 {
    let mut rand = EnchantRng::new(current.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add((slot as u64) << 32).wrapping_add(cost as u64) ^ 0xD1B5_4A32_D192_ED03);
    let next = rand.next_int(i32::MAX);
    if next <= 0 { 1 } else { next as u64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_26_4_enchantments() {
        assert_eq!(DEFS.len(), 43);
        assert_eq!(DEFS.iter().filter(|d| d.in_table).count(), 36);
        assert!(DEFS.iter().all(|d| level_in_window(d, 1) && d.weight > 0 && d.max_level >= 1));
        assert!(find("minecraft:sharpness").unwrap().in_table);
        assert!(!find("minecraft:mending").unwrap().in_table);
        assert!(!find("minecraft:wind_burst").unwrap().in_table);
        let sharp = find("minecraft:sharpness").unwrap();
        assert!(sharp.supported.contains(&"minecraft:diamond_sword"));
        assert!(sharp.primary.unwrap().contains(&"minecraft:diamond_sword"));
        let prot = find("minecraft:protection").unwrap();
        assert!(prot.exclusive.contains(&"minecraft:fire_protection"));
        // 互斥集合按原版标签展开，自身可出现在集合里，兼容性检查会先比较 id。
        assert!(!are_compatible(prot, find("minecraft:fire_protection").unwrap()));
        assert!(are_compatible(prot, find("minecraft:sharpness").unwrap()));
    }

    #[test]
    fn enchantability_matches_26_4_item_properties() {
        assert_eq!(item_enchantability("minecraft:wooden_sword"), Some(15));
        assert_eq!(item_enchantability("minecraft:stone_pickaxe"), Some(5));
        assert_eq!(item_enchantability("minecraft:copper_axe"), Some(13));
        assert_eq!(item_enchantability("minecraft:iron_pickaxe"), Some(14));
        assert_eq!(item_enchantability("minecraft:golden_helmet"), Some(25));
        assert_eq!(item_enchantability("minecraft:diamond_sword"), Some(10));
        assert_eq!(item_enchantability("minecraft:netherite_spear"), Some(15));
        assert_eq!(item_enchantability("minecraft:leather_boots"), Some(15));
        assert_eq!(item_enchantability("minecraft:chainmail_chestplate"), Some(12));
        assert_eq!(item_enchantability("minecraft:turtle_helmet"), Some(9));
        assert_eq!(item_enchantability("minecraft:copper_boots"), Some(8));
        assert_eq!(item_enchantability("minecraft:bow"), Some(1));
        assert_eq!(item_enchantability("minecraft:book"), Some(1));
        assert_eq!(item_enchantability("minecraft:fishing_rod"), Some(1));
        assert_eq!(item_enchantability("minecraft:crossbow"), Some(1));
        assert_eq!(item_enchantability("minecraft:trident"), Some(1));
        assert_eq!(item_enchantability("minecraft:mace"), Some(15));
        assert_eq!(item_enchantability("minecraft:shears"), None);
        assert_eq!(item_enchantability("minecraft:elytra"), None);
        assert_eq!(item_enchantability("minecraft:shield"), None);
        assert_eq!(item_enchantability("minecraft:dirt"), None);
        assert_eq!(item_enchantability("diamond_sword"), Some(10));
    }

    #[test]
    fn offers_use_bookshelf_power_and_level_windows() {
        let low = roll_offers(42, 14, 0);
        assert_eq!(low, roll_offers(42, 14, 0));
        assert!(low[0] >= 1);
        for i in 0..3 { assert!(low[i] == 0 || low[i] >= i as i32 + 1); }
        let high = roll_offers(42, 14, 15);
        assert!(high[0] >= 2);
        assert!(high[1] >= 6);
        assert!(high[2] >= 30);
        assert_ne!(low, high);
        assert_eq!(roll_offers(42, 14, 100), roll_offers(42, 14, 15));
        assert_eq!(roll_offers(42, 0, 15), [0, 0, 0]);
        assert_eq!(roll_offers(42, -1, 15), [0, 0, 0]);
    }

    #[test]
    fn available_filters_by_item_and_cost_window() {
        let sharp = find("minecraft:sharpness").unwrap();
        let lo = sharp.min_base;
        let list = available(lo, "minecraft:diamond_sword", false);
        assert!(list.iter().any(|(d, _)| d.id == sharp.id));
        assert!(list.iter().all(|(d, lvl)| d.supported.contains(&"minecraft:diamond_sword") && d.primary.map_or(true, |p| p.contains(&"minecraft:diamond_sword")) && *lvl >= 1 && *lvl <= d.max_level));
        assert!(!available(lo, "minecraft:diamond_helmet", false).iter().any(|(d, _)| d.id == sharp.id));
        assert!(available(lo, "minecraft:diamond_helmet", false).iter().any(|(d, _)| d.id == "minecraft:protection"));
        let mut book_ids = std::collections::BTreeSet::new();
        for cost in 1..=100 {
            let books = available(cost, "minecraft:book", true);
            assert!(books.iter().all(|(d, _)| d.in_table));
            for (d, _) in books { book_ids.insert(d.id); }
        }
        assert_eq!(book_ids.len(), 36);
        // 剪刀虽在部分附魔的 supported 标签里，但没有 enchantable 组件，附魔台入口会先拒绝。
        assert!(item_enchantability("minecraft:shears").is_none());
        assert!(enchant_list(7, "minecraft:shears", 0, 50).is_empty());
        assert!(available(10_000, "minecraft:diamond_sword", false).is_empty());
    }

    #[test]
    fn enchant_list_is_deterministic_and_obeys_constraints() {
        let mut saw_multiple = false;
        for seed in 1..300u64 {
            let list = enchant_list(seed, "minecraft:diamond_sword", 0, 30);
            assert_eq!(list, enchant_list(seed, "minecraft:diamond_sword", 0, 30));
            if list.len() > 1 { saw_multiple = true; }
            for (id, lvl) in &list {
                let def = find(id).unwrap();
                assert!(def.in_table && def.supported.contains(&"minecraft:diamond_sword"));
                assert!(*lvl >= 1 && *lvl <= def.max_level);
            }
            for a in 0..list.len() {
                for b in a + 1..list.len() {
                    assert!(are_compatible(find(&list[a].0).unwrap(), find(&list[b].0).unwrap()));
                }
            }
        }
        assert!(saw_multiple);
        assert!(enchant_list(7, "minecraft:dirt", 0, 30).is_empty());
        assert!(enchant_list(7, "minecraft:shears", 0, 30).is_empty());
        let mut saw_book = false;
        for seed in 1..200u64 {
            let list = enchant_list(seed, "minecraft:book", 2, 30);
            if !list.is_empty() { saw_book = true; }
            assert!(list.iter().all(|(id, lvl)| { let d = find(id).unwrap(); d.in_table && *lvl >= 1 && *lvl <= d.max_level }));
        }
        assert!(saw_book);
    }

    #[test]
    fn next_seed_is_nonzero_and_varies_by_slot_and_cost() {
        let a = next_seed(DEFAULT_SEED, 0, 1);
        let b = next_seed(DEFAULT_SEED, 1, 1);
        let c = next_seed(DEFAULT_SEED, 0, 2);
        assert!(a > 0 && b > 0 && c > 0);
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_eq!(a, next_seed(DEFAULT_SEED, 0, 1));
    }
}
