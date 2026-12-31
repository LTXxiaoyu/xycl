//! Single-player banners and wall banners (26.4 `BannerBlock` / `WallBannerBlock`).
//!
//! Standing banners store a 16-value `rotation`; wall banners store a horizontal
//! `facing`. Both require a solid support block (below / behind) and are removed
//! without drops when that support disappears. Pattern layers (max 6) and the
//! custom name live in the banner block entity and are copied into the dropped
//! banner item.

use std::collections::HashMap;

use xycl_game::drops::LocalItemComponents;
use xycl_game::nbt::Nbt;
use xycl_render::blockstate::BlockStateTable;

/// DyeColor ordinal order (white .. black).
pub const BANNER_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// `BannerBlockEntity.MAX_PATTERNS`.
pub const MAX_PATTERNS: usize = 6;

#[derive(Clone, PartialEq, Debug, Default)]
pub struct LocalBanner {
    pub patterns: Vec<(String, i32)>,
    pub name: Option<String>,
}

impl LocalBanner {
    pub fn from_components(components: &LocalItemComponents) -> Self {
        Self {
            patterns: components.banner_patterns.iter().take(MAX_PATTERNS).cloned().collect(),
            name: components.name.clone(),
        }
    }

    pub fn components(&self) -> LocalItemComponents {
        LocalItemComponents {
            name: self.name.clone(),
            banner_patterns: self.patterns.clone(),
            ..Default::default()
        }
    }

    /// Block entity NBT shape consumed by the renderer and by the 26.4
    /// `BannerBlockEntity` save format (`patterns` list of `{pattern, color}`, optional `CustomName`).
    pub fn nbt(&self) -> Nbt {
        let patterns = self.patterns.iter().take(MAX_PATTERNS).map(|(pattern, color)| {
            Nbt::Compound(vec![
                ("pattern".to_string(), Nbt::String(pattern.clone())),
                ("color".to_string(), Nbt::Int(*color)),
            ])
        }).collect();
        let mut root = vec![
            ("id".to_string(), Nbt::String("minecraft:banner".to_string())),
            ("patterns".to_string(), Nbt::List(patterns)),
        ];
        if let Some(name) = &self.name {
            root.push(("CustomName".to_string(), Nbt::String(name.clone())));
        }
        Nbt::Compound(root)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, Debug, Default)]
pub struct LocalBannerSave {
    #[serde(default)]
    pub x: i64,
    #[serde(default)]
    pub y: i64,
    #[serde(default)]
    pub z: i64,
    #[serde(default)]
    pub patterns: Vec<(String, i32)>,
    #[serde(default)]
    pub name: Option<String>,
}

pub fn local_banner_from_save(save: &LocalBannerSave) -> LocalBanner {
    LocalBanner {
        patterns: save.patterns.iter().take(MAX_PATTERNS).cloned().collect(),
        name: save.name.clone(),
    }
}

pub fn local_banner_to_save(pos: [i32; 3], banner: &LocalBanner) -> LocalBannerSave {
    LocalBannerSave {
        x: pos[0] as i64,
        y: pos[1] as i64,
        z: pos[2] as i64,
        patterns: banner.patterns.clone(),
        name: banner.name.clone(),
    }
}

fn color_of<'a>(name: &'a str, suffix: &str) -> Option<&'a str> {
    let short = name.strip_prefix("minecraft:").unwrap_or(name);
    let color = short.strip_suffix(suffix)?;
    BANNER_COLORS.contains(&color).then_some(color)
}

pub fn color_index(name: &str) -> Option<i32> {
    let color = color_of(name, "_banner")?;
    BANNER_COLORS.iter().position(|c| *c == color).map(|i| i as i32)
}

pub fn is_standing_banner(name: &str) -> bool {
    color_of(name, "_banner").is_some()
}

pub fn is_wall_banner(name: &str) -> bool {
    color_of(name, "_wall_banner").is_some()
}

pub fn is_banner(name: &str) -> bool {
    is_standing_banner(name) || is_wall_banner(name)
}

pub fn is_banner_item(item: &str) -> bool {
    is_standing_banner(item)
}

pub fn wall_block_for(item: &str) -> Option<String> {
    color_of(item, "_banner").map(|c| format!("minecraft:{c}_wall_banner"))
}

/// Both standing and wall banners drop the standing banner item (26.4 loot tables
/// do not require a tool and copy the block entity patterns/custom name).
pub fn drop_item(name: &str) -> Option<String> {
    if let Some(c) = color_of(name, "_wall_banner") {
        Some(format!("minecraft:{c}_banner"))
    } else {
        color_of(name, "_banner").map(|c| format!("minecraft:{c}_banner"))
    }
}

/// `RotationSegment.convertToSegment(player yaw + 180)` in 26.4:
/// round((yaw + 180) * 16 / 360) & 15. Unlike skulls, standing banners use the
/// same orientation formula as signs.
pub fn rotation_from_yaw(yaw: f32) -> u32 {
    let deg = yaw + 180.0;
    ((deg * 16.0 / 360.0 + 0.5).floor() as i32).rem_euclid(16) as u32
}

/// `WallBannerBlock.getStateForPlacement`: FACING is the clicked face normal.
pub fn facing_from_off(off: (i32, i32, i32)) -> Option<&'static str> {
    match off {
        (1, 0, 0) => Some("east"),
        (-1, 0, 0) => Some("west"),
        (0, 0, 1) => Some("south"),
        (0, 0, -1) => Some("north"),
        _ => None,
    }
}

/// Placement state for a banner item clicked on a block face (`off` is the
/// clicked face offset: top = standing, horizontal = wall banner, bottom unsupported).
pub fn placement_state(table: &BlockStateTable, item: &str, off: (i32, i32, i32), yaw: f32) -> u32 {
    if !is_banner_item(item) {
        return 0;
    }
    if off == (0, 1, 0) {
        let rotation = rotation_from_yaw(yaw).to_string();
        table.find_state(item, &[("rotation", rotation.as_str())]).unwrap_or(0)
    } else if let Some(facing) = facing_from_off(off) {
        wall_block_for(item)
            .and_then(|wall| table.find_state(&wall, &[("facing", facing)]))
            .unwrap_or(0)
    } else {
        0
    }
}

/// `canSurvive` support offset: standing banners need the block below, wall
/// banners the block behind their facing direction.
pub fn support_offset(table: &BlockStateTable, state: u32) -> Option<[i32; 3]> {
    let name = table.block_name(state)?;
    if is_standing_banner(name) {
        return Some([0, -1, 0]);
    }
    if is_wall_banner(name) {
        return match crate::signs::prop(table, state, "facing")? {
            "north" => Some([0, 0, 1]),
            "south" => Some([0, 0, -1]),
            "west" => Some([1, 0, 0]),
            "east" => Some([-1, 0, 0]),
            _ => None,
        };
    }
    None
}

/// True when the banner's canSurvive support block is solid. Unloaded chunks
/// are treated as supported so distant banners are not removed prematurely.
pub fn support_ok(
    world: &xycl_game::world::World,
    table: &BlockStateTable,
    solid_states: &[bool],
    pos: [i32; 3],
    state: u32,
) -> bool {
    let Some(offset) = support_offset(table, state) else { return true };
    let sp = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
    if world.get(pos[0] >> 4, pos[2] >> 4).is_none() || world.get(sp[0] >> 4, sp[2] >> 4).is_none() {
        return true;
    }
    let support = world.block_state(sp[0], sp[1], sp[2]);
    solid_states.get(support as usize).copied().unwrap_or(false)
}

/// Create/refresh banner block entities in the world (required by the renderer
/// and by block entity serialization). Existing identical NBT is left untouched.
pub fn sync_entities(world: &mut xycl_game::world::World, table: &BlockStateTable, banners: &HashMap<[i32; 3], LocalBanner>) {
    for (pos, banner) in banners {
        let state = world.block_state(pos[0], pos[1], pos[2]);
        if !table.block_name(state).map(is_banner).unwrap_or(false) {
            continue;
        }
        let nbt = banner.nbt();
        let same = world.block_entity_at(pos[0], pos[1], pos[2]).map(|be| be.nbt == nbt).unwrap_or(false);
        if !same {
            world.set_block_entity(pos[0], pos[1], pos[2], 0, nbt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banner_items_map_to_standing_blocks_and_wall_drops() {
        for color in BANNER_COLORS {
            let standing = format!("minecraft:{color}_banner");
            let wall = format!("minecraft:{color}_wall_banner");
            assert!(is_standing_banner(&standing) && is_banner(&standing));
            assert!(is_wall_banner(&wall) && is_banner(&wall));
            assert!(is_banner_item(&standing) && !is_banner_item(&wall));
            assert_eq!(wall_block_for(&standing), Some(wall.clone()));
            assert_eq!(drop_item(&standing), Some(standing.clone()));
            assert_eq!(drop_item(&wall), Some(standing));
        }
        assert!(!is_banner("minecraft:red_wall_banner_pattern"));
        assert!(!is_banner("minecraft:white_bed"));
        assert_eq!(drop_item("minecraft:stone"), None);
        assert_eq!(wall_block_for("minecraft:red_bed"), None);
    }

    #[test]
    fn banner_placement_rotation_and_facing_follow_26_4() {
        let table = BlockStateTable::load();
        for color in BANNER_COLORS {
            let standing = format!("minecraft:{color}_banner");
            let wall = format!("minecraft:{color}_wall_banner");
            // yaw 0 looks south: rotation = (0 + 180) * 16 / 360 = 8.
            let top = placement_state(&table, &standing, (0, 1, 0), 0.0);
            assert_eq!(table.block_name(top), Some(standing.as_str()));
            assert_eq!(top, table.find_state(&standing, &[("rotation", "8")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, 1, 0), 90.0), table.find_state(&standing, &[("rotation", "12")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, 1, 0), -90.0), table.find_state(&standing, &[("rotation", "4")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, 1, 0), 180.0), table.find_state(&standing, &[("rotation", "0")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, 1, 0), 360.0), top);
            assert_eq!(placement_state(&table, &standing, (1, 0, 0), 0.0), table.find_state(&wall, &[("facing", "east")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (-1, 0, 0), 0.0), table.find_state(&wall, &[("facing", "west")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, 0, 1), 0.0), table.find_state(&wall, &[("facing", "south")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, 0, -1), 0.0), table.find_state(&wall, &[("facing", "north")]).unwrap());
            assert_eq!(placement_state(&table, &standing, (0, -1, 0), 0.0), 0);
        }
        assert_eq!(placement_state(&table, "minecraft:stone", (0, 1, 0), 0.0), 0);
    }

    #[test]
    fn banner_support_offsets_point_to_block_behind_facing() {
        let table = BlockStateTable::load();
        let standing = placement_state(&table, "minecraft:red_banner", (0, 1, 0), 0.0);
        assert_eq!(support_offset(&table, standing), Some([0, -1, 0]));
        for (off, expected) in [((0, 0, -1), [0, 0, 1]), ((0, 0, 1), [0, 0, -1]), ((-1, 0, 0), [1, 0, 0]), ((1, 0, 0), [-1, 0, 0])] {
            let wall = placement_state(&table, "minecraft:blue_banner", off, 0.0);
            assert_eq!(support_offset(&table, wall), Some(expected));
        }
        assert_eq!(support_offset(&table, 0), None);
    }

    #[test]
    fn banner_components_round_trip_with_nbt_patterns_and_name() {
        let components = LocalItemComponents {
            name: Some("Flag".to_string()),
            banner_patterns: vec![("minecraft:stripe_top".to_string(), 14), ("minecraft:cross".to_string(), 1)],
            ..Default::default()
        };
        let banner = LocalBanner::from_components(&components);
        let nbt = banner.nbt();
        let Nbt::Compound(root) = &nbt else { panic!("banner nbt must be a compound") };
        let looks = |key: &str, value: &Nbt| root.iter().any(|(k, v)| k == key && v == value);
        assert!(looks("id", &Nbt::String("minecraft:banner".to_string())));
        assert!(looks("CustomName", &Nbt::String("Flag".to_string())));
        let Some(Nbt::List(patterns)) = root.iter().find(|(k, _)| k == "patterns").map(|(_, v)| v) else { panic!("missing patterns") };
        assert_eq!(patterns.len(), 2);
        assert_eq!(patterns[0], Nbt::Compound(vec![("pattern".to_string(), Nbt::String("minecraft:stripe_top".to_string())), ("color".to_string(), Nbt::Int(14))]));
        assert_eq!(banner.components(), components);
        // The save form keeps patterns and custom name and caps at MAX_PATTERNS.
        let save = local_banner_to_save([1, 2, 3], &banner);
        let round = local_banner_from_save(&save);
        assert_eq!(round, banner);
        let many = LocalBanner { patterns: (0..9).map(|i| (format!("p{i}"), i)).collect(), name: None };
        assert_eq!(LocalBanner::from_components(&many.components()).patterns.len(), MAX_PATTERNS);
    }
}
