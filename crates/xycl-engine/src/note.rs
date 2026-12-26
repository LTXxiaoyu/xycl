//! Single-player note blocks (26.4).
//!
//! The 26.4 client blockstate table has a single `note_block` variant (no
//! instrument/note/powered properties), so the engine keeps that state
//! out-of-band alongside the block. Instruments come from the 26.4 block
//! registry: a block placed above the note block (mob heads / custom heads)
//! wins, otherwise the block below decides the instrument. Vanilla note
//! particles and custom head sounds (block-entity NBT) are not modelled.

use xycl_game::world::World;
use xycl_render::blockstate::BlockStateTable;

/// Notes range over 0..=24; clicking a note block advances to the next note.
pub const NOTE_COUNT: u8 = 25;
/// Note blocks play at volume 3.0.
pub const VOLUME: f32 = 3.0;

const BASE_INSTRUMENTS: [&str; 20] = [
    "harp", "basedrum", "snare", "hat", "bass", "flute", "bell", "guitar", "chime",
    "xylophone", "iron_xylophone", "cow_bell", "didgeridoo", "bit", "banjo", "pling",
    "trumpet", "trumpet_exposed", "trumpet_weathered", "trumpet_oxidized",
];

const HEAD_INSTRUMENTS: [&str; 6] = [
    "zombie", "skeleton", "creeper", "dragon", "wither_skeleton", "piglin",
];

/// Non-harp block instruments, sorted by full block name.
/// Derived from the 26.4 block registry (`Blocks.java` properties and copies);
/// the copper families use the four trumpet instruments.
const BLOCK_INSTRUMENTS: [(&str, &str); 615] = [
    ("minecraft:acacia_door", "bass"), ("minecraft:acacia_fence", "bass"), ("minecraft:acacia_fence_gate", "bass"), ("minecraft:acacia_hanging_sign", "bass"),
    ("minecraft:acacia_log", "bass"), ("minecraft:acacia_planks", "bass"), ("minecraft:acacia_pressure_plate", "bass"), ("minecraft:acacia_shelf", "bass"),
    ("minecraft:acacia_sign", "bass"), ("minecraft:acacia_slab", "bass"), ("minecraft:acacia_stairs", "bass"), ("minecraft:acacia_trapdoor", "bass"),
    ("minecraft:acacia_wall_hanging_sign", "bass"), ("minecraft:acacia_wall_sign", "bass"), ("minecraft:acacia_wood", "bass"), ("minecraft:andesite", "basedrum"),
    ("minecraft:andesite_slab", "basedrum"), ("minecraft:andesite_stairs", "basedrum"), ("minecraft:andesite_wall", "basedrum"), ("minecraft:bamboo_block", "bass"),
    ("minecraft:bamboo_door", "bass"), ("minecraft:bamboo_fence", "bass"), ("minecraft:bamboo_fence_gate", "bass"), ("minecraft:bamboo_hanging_sign", "bass"),
    ("minecraft:bamboo_mosaic", "bass"), ("minecraft:bamboo_mosaic_slab", "bass"), ("minecraft:bamboo_mosaic_stairs", "bass"), ("minecraft:bamboo_planks", "bass"),
    ("minecraft:bamboo_pressure_plate", "bass"), ("minecraft:bamboo_shelf", "bass"), ("minecraft:bamboo_sign", "bass"), ("minecraft:bamboo_slab", "bass"),
    ("minecraft:bamboo_stairs", "bass"), ("minecraft:bamboo_trapdoor", "bass"), ("minecraft:bamboo_wall_hanging_sign", "bass"), ("minecraft:bamboo_wall_sign", "bass"),
    ("minecraft:barrel", "bass"), ("minecraft:basalt", "basedrum"), ("minecraft:beacon", "hat"), ("minecraft:bedrock", "basedrum"),
    ("minecraft:bee_nest", "bass"), ("minecraft:beehive", "bass"), ("minecraft:birch_door", "bass"), ("minecraft:birch_fence", "bass"),
    ("minecraft:birch_fence_gate", "bass"), ("minecraft:birch_hanging_sign", "bass"), ("minecraft:birch_log", "bass"), ("minecraft:birch_planks", "bass"),
    ("minecraft:birch_pressure_plate", "bass"), ("minecraft:birch_shelf", "bass"), ("minecraft:birch_sign", "bass"), ("minecraft:birch_slab", "bass"),
    ("minecraft:birch_stairs", "bass"), ("minecraft:birch_trapdoor", "bass"), ("minecraft:birch_wall_hanging_sign", "bass"), ("minecraft:birch_wall_sign", "bass"),
    ("minecraft:birch_wood", "bass"), ("minecraft:blackstone", "basedrum"), ("minecraft:blackstone_slab", "basedrum"), ("minecraft:blackstone_stairs", "basedrum"),
    ("minecraft:blackstone_wall", "basedrum"), ("minecraft:blast_furnace", "basedrum"), ("minecraft:bone_block", "xylophone"), ("minecraft:bookshelf", "bass"),
    ("minecraft:brain_coral_block", "basedrum"), ("minecraft:brick_slab", "basedrum"), ("minecraft:brick_stairs", "basedrum"), ("minecraft:brick_wall", "basedrum"),
    ("minecraft:bricks", "basedrum"), ("minecraft:brittle_ice", "chime"), ("minecraft:brown_mushroom_block", "bass"), ("minecraft:bubble_coral_block", "basedrum"),
    ("minecraft:calcite", "basedrum"), ("minecraft:calcite_pillar", "basedrum"), ("minecraft:calcite_slab", "basedrum"), ("minecraft:calcite_stairs", "basedrum"),
    ("minecraft:calcite_wall", "basedrum"), ("minecraft:campfire", "bass"), ("minecraft:cartography_table", "bass"), ("minecraft:cherry_door", "bass"),
    ("minecraft:cherry_fence", "bass"), ("minecraft:cherry_fence_gate", "bass"), ("minecraft:cherry_hanging_sign", "bass"), ("minecraft:cherry_log", "bass"),
    ("minecraft:cherry_planks", "bass"), ("minecraft:cherry_pressure_plate", "bass"), ("minecraft:cherry_shelf", "bass"), ("minecraft:cherry_sign", "bass"),
    ("minecraft:cherry_slab", "bass"), ("minecraft:cherry_stairs", "bass"), ("minecraft:cherry_trapdoor", "bass"), ("minecraft:cherry_wall_hanging_sign", "bass"),
    ("minecraft:cherry_wall_sign", "bass"), ("minecraft:cherry_wood", "bass"), ("minecraft:chest", "bass"), ("minecraft:chiseled_bookshelf", "bass"),
    ("minecraft:chiseled_cinnabar", "basedrum"), ("minecraft:chiseled_copper", "trumpet"), ("minecraft:chiseled_deepslate", "basedrum"), ("minecraft:chiseled_nether_bricks", "basedrum"),
    ("minecraft:chiseled_packed_ice", "chime"), ("minecraft:chiseled_polished_blackstone", "basedrum"), ("minecraft:chiseled_quartz_block", "basedrum"), ("minecraft:chiseled_red_sandstone", "basedrum"),
    ("minecraft:chiseled_resin_bricks", "basedrum"), ("minecraft:chiseled_sandstone", "basedrum"), ("minecraft:chiseled_stone_bricks", "basedrum"), ("minecraft:chiseled_sulfur", "basedrum"),
    ("minecraft:chiseled_tuff", "basedrum"), ("minecraft:chiseled_tuff_bricks", "basedrum"), ("minecraft:cinnabar", "basedrum"), ("minecraft:cinnabar_brick_slab", "basedrum"),
    ("minecraft:cinnabar_brick_stairs", "basedrum"), ("minecraft:cinnabar_brick_wall", "basedrum"), ("minecraft:cinnabar_bricks", "basedrum"), ("minecraft:cinnabar_slab", "basedrum"),
    ("minecraft:cinnabar_stairs", "basedrum"), ("minecraft:cinnabar_wall", "basedrum"), ("minecraft:clay", "flute"), ("minecraft:coal_block", "basedrum"),
    ("minecraft:coal_ore", "basedrum"), ("minecraft:cobbled_deepslate", "basedrum"), ("minecraft:cobbled_deepslate_slab", "basedrum"), ("minecraft:cobbled_deepslate_stairs", "basedrum"),
    ("minecraft:cobbled_deepslate_wall", "basedrum"), ("minecraft:cobblestone", "basedrum"), ("minecraft:cobblestone_slab", "basedrum"), ("minecraft:cobblestone_stairs", "basedrum"),
    ("minecraft:cobblestone_wall", "basedrum"), ("minecraft:composter", "bass"), ("minecraft:conduit", "hat"), ("minecraft:copper_block", "trumpet"),
    ("minecraft:copper_ore", "basedrum"), ("minecraft:cracked_deepslate_bricks", "basedrum"), ("minecraft:cracked_deepslate_tiles", "basedrum"), ("minecraft:cracked_nether_bricks", "basedrum"),
    ("minecraft:cracked_polished_blackstone_bricks", "basedrum"), ("minecraft:cracked_stone_bricks", "basedrum"), ("minecraft:crafting_table", "bass"), ("minecraft:creaking_heart", "basedrum"),
    ("minecraft:creeper_head", "creeper"), ("minecraft:creeper_wall_head", "creeper"), ("minecraft:crimson_door", "bass"), ("minecraft:crimson_fence", "bass"),
    ("minecraft:crimson_fence_gate", "bass"), ("minecraft:crimson_hanging_sign", "bass"), ("minecraft:crimson_hyphae", "bass"), ("minecraft:crimson_nylium", "basedrum"),
    ("minecraft:crimson_planks", "bass"), ("minecraft:crimson_pressure_plate", "bass"), ("minecraft:crimson_shelf", "bass"), ("minecraft:crimson_sign", "bass"),
    ("minecraft:crimson_slab", "bass"), ("minecraft:crimson_stairs", "bass"), ("minecraft:crimson_stem", "bass"), ("minecraft:crimson_trapdoor", "bass"),
    ("minecraft:crimson_wall_hanging_sign", "bass"), ("minecraft:crimson_wall_sign", "bass"), ("minecraft:crying_obsidian", "basedrum"), ("minecraft:cut_copper", "trumpet"),
    ("minecraft:cut_copper_slab", "trumpet"), ("minecraft:cut_copper_stairs", "trumpet"), ("minecraft:cut_red_sandstone", "basedrum"), ("minecraft:cut_red_sandstone_slab", "basedrum"),
    ("minecraft:cut_sandstone", "basedrum"), ("minecraft:cut_sandstone_slab", "basedrum"), ("minecraft:dark_oak_door", "bass"), ("minecraft:dark_oak_fence", "bass"),
    ("minecraft:dark_oak_fence_gate", "bass"), ("minecraft:dark_oak_hanging_sign", "bass"), ("minecraft:dark_oak_log", "bass"), ("minecraft:dark_oak_planks", "bass"),
    ("minecraft:dark_oak_pressure_plate", "bass"), ("minecraft:dark_oak_shelf", "bass"), ("minecraft:dark_oak_sign", "bass"), ("minecraft:dark_oak_slab", "bass"),
    ("minecraft:dark_oak_stairs", "bass"), ("minecraft:dark_oak_trapdoor", "bass"), ("minecraft:dark_oak_wall_hanging_sign", "bass"), ("minecraft:dark_oak_wall_sign", "bass"),
    ("minecraft:dark_oak_wood", "bass"), ("minecraft:dark_prismarine", "basedrum"), ("minecraft:dark_prismarine_slab", "basedrum"), ("minecraft:dark_prismarine_stairs", "basedrum"),
    ("minecraft:daylight_detector", "bass"), ("minecraft:dead_brain_coral", "basedrum"), ("minecraft:dead_brain_coral_block", "basedrum"), ("minecraft:dead_brain_coral_fan", "basedrum"),
    ("minecraft:dead_brain_coral_wall_fan", "basedrum"), ("minecraft:dead_bubble_coral", "basedrum"), ("minecraft:dead_bubble_coral_block", "basedrum"), ("minecraft:dead_bubble_coral_fan", "basedrum"),
    ("minecraft:dead_bubble_coral_wall_fan", "basedrum"), ("minecraft:dead_fire_coral", "basedrum"), ("minecraft:dead_fire_coral_block", "basedrum"), ("minecraft:dead_fire_coral_fan", "basedrum"),
    ("minecraft:dead_fire_coral_wall_fan", "basedrum"), ("minecraft:dead_horn_coral", "basedrum"), ("minecraft:dead_horn_coral_block", "basedrum"), ("minecraft:dead_horn_coral_fan", "basedrum"),
    ("minecraft:dead_horn_coral_wall_fan", "basedrum"), ("minecraft:dead_tube_coral", "basedrum"), ("minecraft:dead_tube_coral_block", "basedrum"), ("minecraft:dead_tube_coral_fan", "basedrum"),
    ("minecraft:dead_tube_coral_wall_fan", "basedrum"), ("minecraft:deepslate", "basedrum"), ("minecraft:deepslate_brick_slab", "basedrum"), ("minecraft:deepslate_brick_stairs", "basedrum"),
    ("minecraft:deepslate_brick_wall", "basedrum"), ("minecraft:deepslate_bricks", "basedrum"), ("minecraft:deepslate_coal_ore", "basedrum"), ("minecraft:deepslate_copper_ore", "basedrum"),
    ("minecraft:deepslate_diamond_ore", "basedrum"), ("minecraft:deepslate_emerald_ore", "basedrum"), ("minecraft:deepslate_gold_ore", "basedrum"), ("minecraft:deepslate_iron_ore", "basedrum"),
    ("minecraft:deepslate_lapis_ore", "basedrum"), ("minecraft:deepslate_redstone_ore", "basedrum"), ("minecraft:deepslate_tile_slab", "basedrum"), ("minecraft:deepslate_tile_stairs", "basedrum"),
    ("minecraft:deepslate_tile_wall", "basedrum"), ("minecraft:deepslate_tiles", "basedrum"), ("minecraft:diamond_ore", "basedrum"), ("minecraft:diorite", "basedrum"),
    ("minecraft:diorite_slab", "basedrum"), ("minecraft:diorite_stairs", "basedrum"), ("minecraft:diorite_wall", "basedrum"), ("minecraft:dispenser", "basedrum"),
    ("minecraft:dragon_head", "dragon"), ("minecraft:dragon_wall_head", "dragon"), ("minecraft:dripstone_block", "basedrum"), ("minecraft:dropper", "basedrum"),
    ("minecraft:emerald_block", "bit"), ("minecraft:emerald_ore", "basedrum"), ("minecraft:enchanting_table", "basedrum"), ("minecraft:end_portal_frame", "basedrum"),
    ("minecraft:end_stone", "basedrum"), ("minecraft:end_stone_brick_slab", "basedrum"), ("minecraft:end_stone_brick_stairs", "basedrum"), ("minecraft:end_stone_brick_wall", "basedrum"),
    ("minecraft:end_stone_bricks", "basedrum"), ("minecraft:ender_chest", "basedrum"), ("minecraft:exposed_chiseled_copper", "trumpet_exposed"), ("minecraft:exposed_copper_block", "trumpet_exposed"),
    ("minecraft:exposed_cut_copper", "trumpet_exposed"), ("minecraft:exposed_cut_copper_slab", "trumpet_exposed"), ("minecraft:exposed_cut_copper_stairs", "trumpet_exposed"), ("minecraft:fire_coral_block", "basedrum"),
    ("minecraft:fletching_table", "bass"), ("minecraft:furnace", "basedrum"), ("minecraft:gilded_blackstone", "basedrum"), ("minecraft:glass", "hat"),
    ("minecraft:glass_pane", "hat"), ("minecraft:glowstone", "pling"), ("minecraft:gold_block", "bell"), ("minecraft:gold_ore", "basedrum"),
    ("minecraft:granite", "basedrum"), ("minecraft:granite_slab", "basedrum"), ("minecraft:granite_stairs", "basedrum"), ("minecraft:granite_wall", "basedrum"),
    ("minecraft:gravel", "snare"), ("minecraft:hay_block", "banjo"), ("minecraft:heavy_core", "snare"), ("minecraft:horn_coral_block", "basedrum"),
    ("minecraft:ice_crystal", "chime"), ("minecraft:icicle", "chime"), ("minecraft:iron_block", "iron_xylophone"), ("minecraft:iron_ore", "basedrum"),
    ("minecraft:jukebox", "bass"), ("minecraft:jungle_door", "bass"), ("minecraft:jungle_fence", "bass"), ("minecraft:jungle_fence_gate", "bass"),
    ("minecraft:jungle_hanging_sign", "bass"), ("minecraft:jungle_log", "bass"), ("minecraft:jungle_planks", "bass"), ("minecraft:jungle_pressure_plate", "bass"),
    ("minecraft:jungle_shelf", "bass"), ("minecraft:jungle_sign", "bass"), ("minecraft:jungle_slab", "bass"), ("minecraft:jungle_stairs", "bass"),
    ("minecraft:jungle_trapdoor", "bass"), ("minecraft:jungle_wall_hanging_sign", "bass"), ("minecraft:jungle_wall_sign", "bass"), ("minecraft:jungle_wood", "bass"),
    ("minecraft:lapis_ore", "basedrum"), ("minecraft:lectern", "bass"), ("minecraft:loom", "bass"), ("minecraft:magma_block", "basedrum"),
    ("minecraft:mangrove_door", "bass"), ("minecraft:mangrove_fence", "bass"), ("minecraft:mangrove_fence_gate", "bass"), ("minecraft:mangrove_hanging_sign", "bass"),
    ("minecraft:mangrove_log", "bass"), ("minecraft:mangrove_planks", "bass"), ("minecraft:mangrove_pressure_plate", "bass"), ("minecraft:mangrove_roots", "bass"),
    ("minecraft:mangrove_shelf", "bass"), ("minecraft:mangrove_sign", "bass"), ("minecraft:mangrove_slab", "bass"), ("minecraft:mangrove_stairs", "bass"),
    ("minecraft:mangrove_trapdoor", "bass"), ("minecraft:mangrove_wall_hanging_sign", "bass"), ("minecraft:mangrove_wall_sign", "bass"), ("minecraft:mangrove_wood", "bass"),
    ("minecraft:mossy_cobblestone", "basedrum"), ("minecraft:mossy_cobblestone_slab", "basedrum"), ("minecraft:mossy_cobblestone_stairs", "basedrum"), ("minecraft:mossy_cobblestone_wall", "basedrum"),
    ("minecraft:mossy_stone_brick_slab", "basedrum"), ("minecraft:mossy_stone_brick_stairs", "basedrum"), ("minecraft:mossy_stone_brick_wall", "basedrum"), ("minecraft:mossy_stone_bricks", "basedrum"),
    ("minecraft:mud_brick_slab", "basedrum"), ("minecraft:mud_brick_stairs", "basedrum"), ("minecraft:mud_brick_wall", "basedrum"), ("minecraft:mud_bricks", "basedrum"),
    ("minecraft:mushroom_stem", "bass"), ("minecraft:nether_brick_fence", "basedrum"), ("minecraft:nether_brick_slab", "basedrum"), ("minecraft:nether_brick_stairs", "basedrum"),
    ("minecraft:nether_brick_wall", "basedrum"), ("minecraft:nether_bricks", "basedrum"), ("minecraft:nether_gold_ore", "basedrum"), ("minecraft:nether_quartz_ore", "basedrum"),
    ("minecraft:netherrack", "basedrum"), ("minecraft:note_block", "bass"), ("minecraft:oak_door", "bass"), ("minecraft:oak_fence", "bass"),
    ("minecraft:oak_fence_gate", "bass"), ("minecraft:oak_hanging_sign", "bass"), ("minecraft:oak_log", "bass"), ("minecraft:oak_planks", "bass"),
    ("minecraft:oak_pressure_plate", "bass"), ("minecraft:oak_shelf", "bass"), ("minecraft:oak_sign", "bass"), ("minecraft:oak_slab", "bass"),
    ("minecraft:oak_stairs", "bass"), ("minecraft:oak_trapdoor", "bass"), ("minecraft:oak_wall_hanging_sign", "bass"), ("minecraft:oak_wall_sign", "bass"),
    ("minecraft:oak_wood", "bass"), ("minecraft:observer", "basedrum"), ("minecraft:obsidian", "basedrum"), ("minecraft:oxidized_chiseled_copper", "trumpet_oxidized"),
    ("minecraft:oxidized_copper_block", "trumpet_oxidized"), ("minecraft:oxidized_cut_copper", "trumpet_oxidized"), ("minecraft:oxidized_cut_copper_slab", "trumpet_oxidized"), ("minecraft:oxidized_cut_copper_stairs", "trumpet_oxidized"),
    ("minecraft:packed_ice", "chime"), ("minecraft:packed_ice_brick_slab", "chime"), ("minecraft:packed_ice_brick_stairs", "chime"), ("minecraft:packed_ice_brick_wall", "chime"),
    ("minecraft:packed_ice_bricks", "chime"), ("minecraft:pale_oak_door", "bass"), ("minecraft:pale_oak_fence", "bass"), ("minecraft:pale_oak_fence_gate", "bass"),
    ("minecraft:pale_oak_hanging_sign", "bass"), ("minecraft:pale_oak_log", "bass"), ("minecraft:pale_oak_planks", "bass"), ("minecraft:pale_oak_pressure_plate", "bass"),
    ("minecraft:pale_oak_shelf", "bass"), ("minecraft:pale_oak_sign", "bass"), ("minecraft:pale_oak_slab", "bass"), ("minecraft:pale_oak_stairs", "bass"),
    ("minecraft:pale_oak_trapdoor", "bass"), ("minecraft:pale_oak_wall_hanging_sign", "bass"), ("minecraft:pale_oak_wall_sign", "bass"), ("minecraft:pale_oak_wood", "bass"),
    ("minecraft:petrified_oak_slab", "basedrum"), ("minecraft:piglin_head", "piglin"), ("minecraft:piglin_wall_head", "piglin"), ("minecraft:player_head", "custom_head"),
    ("minecraft:player_wall_head", "custom_head"), ("minecraft:pointed_dripstone", "basedrum"), ("minecraft:polished_andesite", "basedrum"), ("minecraft:polished_andesite_slab", "basedrum"),
    ("minecraft:polished_andesite_stairs", "basedrum"), ("minecraft:polished_basalt", "basedrum"), ("minecraft:polished_blackstone", "basedrum"), ("minecraft:polished_blackstone_brick_slab", "basedrum"),
    ("minecraft:polished_blackstone_brick_stairs", "basedrum"), ("minecraft:polished_blackstone_brick_wall", "basedrum"), ("minecraft:polished_blackstone_bricks", "basedrum"), ("minecraft:polished_blackstone_pressure_plate", "basedrum"),
    ("minecraft:polished_blackstone_slab", "basedrum"), ("minecraft:polished_blackstone_stairs", "basedrum"), ("minecraft:polished_blackstone_wall", "basedrum"), ("minecraft:polished_calcite", "basedrum"),
    ("minecraft:polished_calcite_brick_slab", "basedrum"), ("minecraft:polished_calcite_brick_stairs", "basedrum"), ("minecraft:polished_calcite_brick_wall", "basedrum"), ("minecraft:polished_calcite_bricks", "basedrum"),
    ("minecraft:polished_calcite_slab", "basedrum"), ("minecraft:polished_calcite_stairs", "basedrum"), ("minecraft:polished_calcite_wall", "basedrum"), ("minecraft:polished_cinnabar", "basedrum"),
    ("minecraft:polished_cinnabar_slab", "basedrum"), ("minecraft:polished_cinnabar_stairs", "basedrum"), ("minecraft:polished_cinnabar_wall", "basedrum"), ("minecraft:polished_deepslate", "basedrum"),
    ("minecraft:polished_deepslate_slab", "basedrum"), ("minecraft:polished_deepslate_stairs", "basedrum"), ("minecraft:polished_deepslate_wall", "basedrum"), ("minecraft:polished_diorite", "basedrum"),
    ("minecraft:polished_diorite_slab", "basedrum"), ("minecraft:polished_diorite_stairs", "basedrum"), ("minecraft:polished_granite", "basedrum"), ("minecraft:polished_granite_slab", "basedrum"),
    ("minecraft:polished_granite_stairs", "basedrum"), ("minecraft:polished_sulfur", "basedrum"), ("minecraft:polished_sulfur_slab", "basedrum"), ("minecraft:polished_sulfur_stairs", "basedrum"),
    ("minecraft:polished_sulfur_wall", "basedrum"), ("minecraft:polished_tuff", "basedrum"), ("minecraft:polished_tuff_slab", "basedrum"), ("minecraft:polished_tuff_stairs", "basedrum"),
    ("minecraft:polished_tuff_wall", "basedrum"), ("minecraft:poplar_door", "bass"), ("minecraft:poplar_fence", "bass"), ("minecraft:poplar_fence_gate", "bass"),
    ("minecraft:poplar_hanging_sign", "bass"), ("minecraft:poplar_log", "bass"), ("minecraft:poplar_planks", "bass"), ("minecraft:poplar_pressure_plate", "bass"),
    ("minecraft:poplar_shelf", "bass"), ("minecraft:poplar_sign", "bass"), ("minecraft:poplar_slab", "bass"), ("minecraft:poplar_stairs", "bass"),
    ("minecraft:poplar_trapdoor", "bass"), ("minecraft:poplar_wall_hanging_sign", "bass"), ("minecraft:poplar_wall_sign", "bass"), ("minecraft:poplar_wood", "bass"),
    ("minecraft:potent_sulfur", "basedrum"), ("minecraft:prismarine", "basedrum"), ("minecraft:prismarine_brick_slab", "basedrum"), ("minecraft:prismarine_brick_stairs", "basedrum"),
    ("minecraft:prismarine_bricks", "basedrum"), ("minecraft:prismarine_slab", "basedrum"), ("minecraft:prismarine_stairs", "basedrum"), ("minecraft:prismarine_wall", "basedrum"),
    ("minecraft:pumpkin", "didgeridoo"), ("minecraft:purpur_block", "basedrum"), ("minecraft:purpur_pillar", "basedrum"), ("minecraft:purpur_slab", "basedrum"),
    ("minecraft:purpur_stairs", "basedrum"), ("minecraft:quartz_block", "basedrum"), ("minecraft:quartz_bricks", "basedrum"), ("minecraft:quartz_pillar", "basedrum"),
    ("minecraft:quartz_slab", "basedrum"), ("minecraft:quartz_stairs", "basedrum"), ("minecraft:raw_copper_block", "basedrum"), ("minecraft:raw_gold_block", "basedrum"),
    ("minecraft:raw_iron_block", "basedrum"), ("minecraft:red_mushroom_block", "bass"), ("minecraft:red_nether_brick_slab", "basedrum"), ("minecraft:red_nether_brick_stairs", "basedrum"),
    ("minecraft:red_nether_brick_wall", "basedrum"), ("minecraft:red_nether_bricks", "basedrum"), ("minecraft:red_sand", "snare"), ("minecraft:red_sandstone", "basedrum"),
    ("minecraft:red_sandstone_slab", "basedrum"), ("minecraft:red_sandstone_stairs", "basedrum"), ("minecraft:red_sandstone_wall", "basedrum"), ("minecraft:redstone_ore", "basedrum"),
    ("minecraft:reinforced_deepslate", "basedrum"), ("minecraft:resin_block", "basedrum"), ("minecraft:resin_brick_slab", "basedrum"), ("minecraft:resin_brick_stairs", "basedrum"),
    ("minecraft:resin_brick_wall", "basedrum"), ("minecraft:resin_bricks", "basedrum"), ("minecraft:respawn_anchor", "basedrum"), ("minecraft:sand", "snare"),
    ("minecraft:sandstone", "basedrum"), ("minecraft:sandstone_slab", "basedrum"), ("minecraft:sandstone_stairs", "basedrum"), ("minecraft:sandstone_wall", "basedrum"),
    ("minecraft:sea_lantern", "hat"), ("minecraft:skeleton_skull", "skeleton"), ("minecraft:skeleton_wall_skull", "skeleton"), ("minecraft:smithing_table", "bass"),
    ("minecraft:smoker", "basedrum"), ("minecraft:smooth_basalt", "basedrum"), ("minecraft:smooth_quartz", "basedrum"), ("minecraft:smooth_quartz_slab", "basedrum"),
    ("minecraft:smooth_quartz_stairs", "basedrum"), ("minecraft:smooth_red_sandstone", "basedrum"), ("minecraft:smooth_red_sandstone_slab", "basedrum"), ("minecraft:smooth_red_sandstone_stairs", "basedrum"),
    ("minecraft:smooth_sandstone", "basedrum"), ("minecraft:smooth_sandstone_slab", "basedrum"), ("minecraft:smooth_sandstone_stairs", "basedrum"), ("minecraft:smooth_stone", "basedrum"),
    ("minecraft:smooth_stone_slab", "basedrum"), ("minecraft:soul_campfire", "bass"), ("minecraft:soul_sand", "cow_bell"), ("minecraft:spawner", "basedrum"),
    ("minecraft:spruce_door", "bass"), ("minecraft:spruce_fence", "bass"), ("minecraft:spruce_fence_gate", "bass"), ("minecraft:spruce_hanging_sign", "bass"),
    ("minecraft:spruce_log", "bass"), ("minecraft:spruce_planks", "bass"), ("minecraft:spruce_pressure_plate", "bass"), ("minecraft:spruce_shelf", "bass"),
    ("minecraft:spruce_sign", "bass"), ("minecraft:spruce_slab", "bass"), ("minecraft:spruce_stairs", "bass"), ("minecraft:spruce_trapdoor", "bass"),
    ("minecraft:spruce_wall_hanging_sign", "bass"), ("minecraft:spruce_wall_sign", "bass"), ("minecraft:spruce_wood", "bass"), ("minecraft:stone", "basedrum"),
    ("minecraft:stone_brick_slab", "basedrum"), ("minecraft:stone_brick_stairs", "basedrum"), ("minecraft:stone_brick_wall", "basedrum"), ("minecraft:stone_bricks", "basedrum"),
    ("minecraft:stone_pressure_plate", "basedrum"), ("minecraft:stone_slab", "basedrum"), ("minecraft:stone_stairs", "basedrum"), ("minecraft:stonecutter", "basedrum"),
    ("minecraft:stripped_acacia_log", "bass"), ("minecraft:stripped_acacia_wood", "bass"), ("minecraft:stripped_bamboo_block", "bass"), ("minecraft:stripped_birch_log", "bass"),
    ("minecraft:stripped_birch_wood", "bass"), ("minecraft:stripped_cherry_log", "bass"), ("minecraft:stripped_cherry_wood", "bass"), ("minecraft:stripped_crimson_hyphae", "bass"),
    ("minecraft:stripped_crimson_stem", "bass"), ("minecraft:stripped_dark_oak_log", "bass"), ("minecraft:stripped_dark_oak_wood", "bass"), ("minecraft:stripped_jungle_log", "bass"),
    ("minecraft:stripped_jungle_wood", "bass"), ("minecraft:stripped_mangrove_log", "bass"), ("minecraft:stripped_mangrove_wood", "bass"), ("minecraft:stripped_oak_log", "bass"),
    ("minecraft:stripped_oak_wood", "bass"), ("minecraft:stripped_pale_oak_log", "bass"), ("minecraft:stripped_pale_oak_wood", "bass"), ("minecraft:stripped_poplar_log", "bass"),
    ("minecraft:stripped_poplar_wood", "bass"), ("minecraft:stripped_spruce_log", "bass"), ("minecraft:stripped_spruce_wood", "bass"), ("minecraft:stripped_warped_hyphae", "bass"),
    ("minecraft:stripped_warped_stem", "bass"), ("minecraft:sulfur", "basedrum"), ("minecraft:sulfur_brick_slab", "basedrum"), ("minecraft:sulfur_brick_stairs", "basedrum"),
    ("minecraft:sulfur_brick_wall", "basedrum"), ("minecraft:sulfur_bricks", "basedrum"), ("minecraft:sulfur_slab", "basedrum"), ("minecraft:sulfur_spike", "basedrum"),
    ("minecraft:sulfur_stairs", "basedrum"), ("minecraft:sulfur_wall", "basedrum"), ("minecraft:suspicious_gravel", "snare"), ("minecraft:suspicious_sand", "snare"),
    ("minecraft:terracotta", "basedrum"), ("minecraft:tinted_glass", "hat"), ("minecraft:trapped_chest", "bass"), ("minecraft:trial_spawner", "basedrum"),
    ("minecraft:tube_coral_block", "basedrum"), ("minecraft:tuff", "basedrum"), ("minecraft:tuff_brick_slab", "basedrum"), ("minecraft:tuff_brick_stairs", "basedrum"),
    ("minecraft:tuff_brick_wall", "basedrum"), ("minecraft:tuff_bricks", "basedrum"), ("minecraft:tuff_slab", "basedrum"), ("minecraft:tuff_stairs", "basedrum"),
    ("minecraft:tuff_wall", "basedrum"), ("minecraft:vault", "basedrum"), ("minecraft:warped_door", "bass"), ("minecraft:warped_fence", "bass"),
    ("minecraft:warped_fence_gate", "bass"), ("minecraft:warped_hanging_sign", "bass"), ("minecraft:warped_hyphae", "bass"), ("minecraft:warped_nylium", "basedrum"),
    ("minecraft:warped_planks", "bass"), ("minecraft:warped_pressure_plate", "bass"), ("minecraft:warped_shelf", "bass"), ("minecraft:warped_sign", "bass"),
    ("minecraft:warped_slab", "bass"), ("minecraft:warped_stairs", "bass"), ("minecraft:warped_stem", "bass"), ("minecraft:warped_trapdoor", "bass"),
    ("minecraft:warped_wall_hanging_sign", "bass"), ("minecraft:warped_wall_sign", "bass"), ("minecraft:waxed_chiseled_copper", "trumpet"), ("minecraft:waxed_copper_block", "trumpet"),
    ("minecraft:waxed_cut_copper", "trumpet"), ("minecraft:waxed_cut_copper_slab", "trumpet"), ("minecraft:waxed_cut_copper_stairs", "trumpet"), ("minecraft:waxed_exposed_chiseled_copper", "trumpet_exposed"),
    ("minecraft:waxed_exposed_copper_block", "trumpet_exposed"), ("minecraft:waxed_exposed_cut_copper", "trumpet_exposed"), ("minecraft:waxed_exposed_cut_copper_slab", "trumpet_exposed"), ("minecraft:waxed_exposed_cut_copper_stairs", "trumpet_exposed"),
    ("minecraft:waxed_oxidized_chiseled_copper", "trumpet_oxidized"), ("minecraft:waxed_oxidized_copper_block", "trumpet_oxidized"), ("minecraft:waxed_oxidized_cut_copper", "trumpet_oxidized"), ("minecraft:waxed_oxidized_cut_copper_slab", "trumpet_oxidized"),
    ("minecraft:waxed_oxidized_cut_copper_stairs", "trumpet_oxidized"), ("minecraft:waxed_weathered_chiseled_copper", "trumpet_weathered"), ("minecraft:waxed_weathered_copper_block", "trumpet_weathered"), ("minecraft:waxed_weathered_cut_copper", "trumpet_weathered"),
    ("minecraft:waxed_weathered_cut_copper_slab", "trumpet_weathered"), ("minecraft:waxed_weathered_cut_copper_stairs", "trumpet_weathered"), ("minecraft:weathered_chiseled_copper", "trumpet_weathered"), ("minecraft:weathered_copper_block", "trumpet_weathered"),
    ("minecraft:weathered_cut_copper", "trumpet_weathered"), ("minecraft:weathered_cut_copper_slab", "trumpet_weathered"), ("minecraft:weathered_cut_copper_stairs", "trumpet_weathered"), ("minecraft:wither_skeleton_skull", "wither_skeleton"),
    ("minecraft:wither_skeleton_wall_skull", "wither_skeleton"), ("minecraft:zombie_head", "zombie"), ("minecraft:zombie_wall_head", "zombie"),
];

pub fn is_note_block(name: &str) -> bool {
    name == "minecraft:note_block"
}

pub fn normalize(instrument: &str) -> &'static str {
    if BASE_INSTRUMENTS.contains(&instrument) {
        for base in BASE_INSTRUMENTS {
            if base == instrument { return base; }
        }
    }
    for head in HEAD_INSTRUMENTS {
        if head == instrument { return head; }
    }
    if instrument == "custom_head" { return "custom_head"; }
    "harp"
}

/// Whether clicking cycles the pitch (all base-block instruments) rather than
/// keeping pitch 1.0 (mob heads and custom heads).
pub fn is_tunable(instrument: &str) -> bool {
    BASE_INSTRUMENTS.contains(&normalize(instrument))
}

/// Mob-head instruments work when placed above the note block and ignore the
/// block below it. Base-block instruments need air above the note block.
pub fn works_above(instrument: &str) -> bool {
    HEAD_INSTRUMENTS.contains(&normalize(instrument)) || normalize(instrument) == "custom_head"
}

pub fn sound_event(instrument: &str) -> &'static str {
    match normalize(instrument) {
        "harp" => "minecraft:block.note_block.harp",
        "basedrum" => "minecraft:block.note_block.basedrum",
        "snare" => "minecraft:block.note_block.snare",
        "hat" => "minecraft:block.note_block.hat",
        "bass" => "minecraft:block.note_block.bass",
        "flute" => "minecraft:block.note_block.flute",
        "bell" => "minecraft:block.note_block.bell",
        "guitar" => "minecraft:block.note_block.guitar",
        "chime" => "minecraft:block.note_block.chime",
        "xylophone" => "minecraft:block.note_block.xylophone",
        "iron_xylophone" => "minecraft:block.note_block.iron_xylophone",
        "cow_bell" => "minecraft:block.note_block.cow_bell",
        "didgeridoo" => "minecraft:block.note_block.didgeridoo",
        "bit" => "minecraft:block.note_block.bit",
        "banjo" => "minecraft:block.note_block.banjo",
        "pling" => "minecraft:block.note_block.pling",
        "trumpet" => "minecraft:block.note_block.trumpet",
        "trumpet_exposed" => "minecraft:block.note_block.trumpet_exposed",
        "trumpet_weathered" => "minecraft:block.note_block.trumpet_weathered",
        "trumpet_oxidized" => "minecraft:block.note_block.trumpet_oxidized",
        "zombie" => "minecraft:block.note_block.imitate.zombie",
        "skeleton" => "minecraft:block.note_block.imitate.skeleton",
        "creeper" => "minecraft:block.note_block.imitate.creeper",
        "dragon" => "minecraft:block.note_block.imitate.ender_dragon",
        "wither_skeleton" => "minecraft:block.note_block.imitate.wither_skeleton",
        "piglin" => "minecraft:block.note_block.imitate.piglin",
        _ => "minecraft:ui.button.click",
    }
}

/// Vanilla pitch for a note: 2^((note - 12) / 12).
pub fn pitch(note: u8) -> f32 {
    let note = note.min(NOTE_COUNT - 1) as f32;
    2.0f32.powf((note - 12.0) / 12.0)
}

/// Sound event and pitch for a note block trigger; custom heads return `None`
/// because their sound only exists in block-entity data in vanilla.
pub fn play_sound(instrument: &str, note: u8) -> Option<(&'static str, f32)> {
    let instrument = normalize(instrument);
    if instrument == "custom_head" {
        return None;
    }
    let pitch = if is_tunable(instrument) { pitch(note) } else { 1.0 };
    Some((sound_event(instrument), pitch))
}

pub fn next_note(note: u8) -> u8 {
    (note.min(NOTE_COUNT - 1) + 1) % NOTE_COUNT
}

pub fn block_instrument(block_name: &str) -> &'static str {
    match BLOCK_INSTRUMENTS.binary_search_by_key(&block_name, |&(block, _)| block) {
        Ok(index) => BLOCK_INSTRUMENTS[index].1,
        Err(_) => "harp",
    }
}

/// 26.4 `NoteBlock.setInstrument`: a working block above wins; otherwise the
/// block below decides, except a working block below forces harp.
pub fn instrument_at(world: &World, table: &BlockStateTable, pos: [i32; 3]) -> &'static str {
    let above = table
        .block_name(world.block_state(pos[0], pos[1] + 1, pos[2]))
        .map(block_instrument)
        .unwrap_or("harp");
    if works_above(above) {
        return above;
    }
    let below = table
        .block_name(world.block_state(pos[0], pos[1] - 1, pos[2]))
        .map(block_instrument)
        .unwrap_or("harp");
    if works_above(below) { "harp" } else { below }
}

/// 26.4 `NoteBlock.playNote`: mob-head instruments always sound; tuned
/// instruments only sound when the block above is air (state 0).
pub fn can_play(world: &World, pos: [i32; 3], instrument: &str) -> bool {
    works_above(instrument) || world.block_state(pos[0], pos[1] + 1, pos[2]) == 0
}

/// Out-of-band note block state (26.4 INSTRUMENT/NOTE/POWERED).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteBlock {
    pub instrument: String,
    pub note: u8,
    pub powered: bool,
}

impl NoteBlock {
    pub fn new(instrument: &str) -> Self {
        Self { instrument: normalize(instrument).to_string(), note: 0, powered: false }
    }

    /// Cycle NOTE 0..=24 (useWithoutItem / attack), returning the new note.
    pub fn tune(&mut self) -> u8 {
        self.note = next_note(self.note);
        self.note
    }

    pub fn refresh_instrument(&mut self, instrument: &str) {
        let instrument = normalize(instrument);
        if self.instrument != instrument {
            self.instrument = instrument.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instrument_table_and_copper_trumpets_follow_26_4() {
        assert!(BLOCK_INSTRUMENTS.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(block_instrument("minecraft:oak_stairs"), "bass");
        assert_eq!(block_instrument("minecraft:oak_log"), "bass");
        assert_eq!(block_instrument("minecraft:sand"), "snare");
        assert_eq!(block_instrument("minecraft:glass"), "hat");
        assert_eq!(block_instrument("minecraft:gold_block"), "bell");
        assert_eq!(block_instrument("minecraft:iron_block"), "iron_xylophone");
        assert_eq!(block_instrument("minecraft:clay"), "flute");
        assert_eq!(block_instrument("minecraft:soul_sand"), "cow_bell");
        assert_eq!(block_instrument("minecraft:glowstone"), "pling");
        assert_eq!(block_instrument("minecraft:pumpkin"), "didgeridoo");
        assert_eq!(block_instrument("minecraft:emerald_block"), "bit");
        assert_eq!(block_instrument("minecraft:beacon"), "hat");
        assert_eq!(block_instrument("minecraft:skeleton_skull"), "skeleton");
        assert_eq!(block_instrument("minecraft:player_head"), "custom_head");
        assert_eq!(block_instrument("minecraft:hay_block"), "banjo");
        assert_eq!(block_instrument("minecraft:packed_ice"), "chime");
        assert_eq!(block_instrument("minecraft:bone_block"), "xylophone");
        assert_eq!(block_instrument("minecraft:note_block"), "bass");
        assert_eq!(block_instrument("minecraft:grass_block"), "harp");
        assert_eq!(block_instrument("minecraft:copper_block"), "trumpet");
        assert_eq!(block_instrument("minecraft:exposed_cut_copper"), "trumpet_exposed");
        assert_eq!(block_instrument("minecraft:weathered_chiseled_copper"), "trumpet_weathered");
        assert_eq!(block_instrument("minecraft:waxed_oxidized_cut_copper_stairs"), "trumpet_oxidized");
        assert_eq!(block_instrument("minecraft:waxed_weathered_cut_copper_slab"), "trumpet_weathered");
        assert_eq!(block_instrument("minecraft:copper_door"), "harp");
        assert_eq!(block_instrument("minecraft:unknown_block"), "harp");
    }

    #[test]
    fn sound_events_pitch_and_tunability_follow_26_4() {
        assert_eq!(sound_event("harp"), "minecraft:block.note_block.harp");
        assert_eq!(sound_event("zombie"), "minecraft:block.note_block.imitate.zombie");
        assert_eq!(sound_event("dragon"), "minecraft:block.note_block.imitate.ender_dragon");
        assert_eq!(sound_event("custom_head"), "minecraft:ui.button.click");
        assert_eq!(sound_event("nonsense"), "minecraft:block.note_block.harp");
        assert!((pitch(0) - 0.5).abs() < 1e-6);
        assert!((pitch(12) - 1.0).abs() < 1e-6);
        assert!((pitch(24) - 2.0).abs() < 1e-6);
        assert!((play_sound("bass", 0).unwrap().1 - 0.5).abs() < 1e-6);
        assert_eq!(play_sound("skeleton", 24).unwrap().1, 1.0);
        assert!(play_sound("custom_head", 5).is_none());
        assert!(is_tunable("trumpet"));
        assert!(!is_tunable("piglin"));
        assert!(works_above("piglin"));
        assert!(!works_above("harp"));
    }

    #[test]
    fn notes_cycle_through_all_25_values() {
        assert_eq!(next_note(0), 1);
        assert_eq!(next_note(23), 24);
        assert_eq!(next_note(24), 0);
        let mut block = NoteBlock::new("bass");
        for expected in 1..=24 {
            assert_eq!(block.tune(), expected);
        }
        assert_eq!(block.tune(), 0);
        block.refresh_instrument("weird");
        assert_eq!(block.instrument, "harp");
    }
}
