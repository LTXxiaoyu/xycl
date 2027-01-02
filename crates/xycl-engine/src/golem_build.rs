use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

pub const CARVED: &str = "minecraft:carved_pumpkin";
pub const JACK: &str = "minecraft:jack_o_lantern";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Snow,
    Iron,
    Copper,
}

impl Kind {
    pub fn entity(self) -> &'static str {
        match self {
            Kind::Snow => "minecraft:snow_golem",
            Kind::Iron => "minecraft:iron_golem",
            Kind::Copper => "minecraft:copper_golem",
        }
    }
}

pub struct Build {
    pub kind: Kind,
    pub spawn: [f64; 3],
    pub copper_stage: u8,
    pub changes: Vec<([i32; 3], u32)>,
}

pub fn is_pumpkin(name: &str) -> bool {
    name == CARVED || name == JACK
}

fn name_at<'a>(world: &World, table: &'a BlockStateTable, pos: [i32; 3]) -> Option<&'a str> {
    table.block_name(world.block_state(pos[0], pos[1], pos[2]))
}

fn is_air(world: &World, pos: [i32; 3]) -> bool {
    world.block_state(pos[0], pos[1], pos[2]) == 0
}

fn copper_block_stage(name: &str) -> Option<u8> {
    let (_, base, stage) = crate::copper::decompose(name)?;
    if crate::copper::BASES[base] == "copper_block" { Some(stage) } else { None }
}

pub fn carved_pumpkin_state(table: &BlockStateTable, facing: &str) -> Option<u32> {
    table.find_state(CARVED, &[("facing", facing)])
}

pub fn carved_facing(yaw: f32, face: i32) -> &'static str {
    if face <= 1 {
        let index = (((yaw as f64) / 90.0 + 0.5).floor() as i64).rem_euclid(4);
        ["north", "east", "south", "west"][index as usize]
    } else {
        match face {
            2 => "north",
            3 => "south",
            4 => "west",
            5 => "east",
            _ => "north",
        }
    }
}

pub fn facing_vector(facing: &str) -> (f64, f64) {
    match facing {
        "north" => (0.0, -1.0),
        "south" => (0.0, 1.0),
        "west" => (-1.0, 0.0),
        "east" => (1.0, 0.0),
        _ => (0.0, 0.0),
    }
}

fn snow_base(world: &World, table: &BlockStateTable, top: [i32; 3]) -> bool {
    name_at(world, table, [top[0], top[1] - 1, top[2]]) == Some("minecraft:snow_block")
        && name_at(world, table, [top[0], top[1] - 2, top[2]]) == Some("minecraft:snow_block")
}

fn iron_base(world: &World, table: &BlockStateTable, top: [i32; 3]) -> bool {
    let y1 = top[1] - 1;
    let y2 = top[1] - 2;
    let x = top[0];
    let z = top[2];
    name_at(world, table, [x - 1, y1, z]) == Some("minecraft:iron_block")
        && name_at(world, table, [x, y1, z]) == Some("minecraft:iron_block")
        && name_at(world, table, [x + 1, y1, z]) == Some("minecraft:iron_block")
        && is_air(world, [x - 1, y2, z])
        && name_at(world, table, [x, y2, z]) == Some("minecraft:iron_block")
        && is_air(world, [x + 1, y2, z])
}

fn copper_base(world: &World, table: &BlockStateTable, top: [i32; 3]) -> Option<(u8, bool)> {
    let below = name_at(world, table, [top[0], top[1] - 1, top[2]])?;
    let (waxed, base, stage) = crate::copper::decompose(below)?;
    if crate::copper::BASES[base] == "copper_block" {
        let _ = copper_block_stage(below)?;
        Some((stage, waxed))
    } else {
        None
    }
}

pub fn can_spawn_base(world: &World, table: &BlockStateTable, top: [i32; 3]) -> bool {
    snow_base(world, table, top) || iron_base(world, table, top) || copper_base(world, table, top).is_some()
}

pub fn construct(world: &World, table: &BlockStateTable, pos: [i32; 3], state: u32) -> Option<Build> {
    let name = table.block_name(state)?;
    if !is_pumpkin(name) {
        return None;
    }
    let x = pos[0];
    let y = pos[1];
    let z = pos[2];
    if snow_base(world, table, pos) {
        return Some(Build {
            kind: Kind::Snow,
            spawn: [x as f64 + 0.5, y as f64 - 2.0 + 0.05, z as f64 + 0.5],
            copper_stage: 0,
            changes: vec![(pos, 0), ([x, y - 1, z], 0), ([x, y - 2, z], 0)],
        });
    }
    if iron_base(world, table, pos) && is_air(world, [x - 1, y, z]) && is_air(world, [x + 1, y, z]) {
        let mut changes = Vec::new();
        changes.push(([x - 1, y, z], 0));
        changes.push((pos, 0));
        changes.push(([x + 1, y, z], 0));
        for dy in 1..=2 {
            for dx in -1..=1 {
                changes.push(([x + dx, y - dy, z], 0));
            }
        }
        return Some(Build {
            kind: Kind::Iron,
            spawn: [x as f64 + 0.5, y as f64 - 2.0 + 0.05, z as f64 + 0.5],
            copper_stage: 0,
            changes,
        });
    }
    let (stage, waxed) = copper_base(world, table, pos)?;
    let facing = parse_props(table.variant_key(state)).get("facing").copied().unwrap_or("north");
    let chest_name = crate::copper::name_for(waxed, 11, stage);
    let chest = table.find_state(&chest_name, &[("facing", facing), ("type", "single"), ("waterlogged", "false")])?;
    Some(Build {
        kind: Kind::Copper,
        spawn: [x as f64 + 0.5, y as f64 + 0.05, z as f64 + 0.5],
        copper_stage: stage,
        changes: vec![(pos, 0), ([x, y - 1, z], chest)],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carved_facing_follows_player_and_clicked_face() {
        assert_eq!(carved_facing(0.0, 1), "north");
        assert_eq!(carved_facing(90.0, 1), "east");
        assert_eq!(carved_facing(180.0, 0), "south");
        assert_eq!(carved_facing(270.0, 1), "west");
        assert_eq!(carved_facing(45.0, 1), "east");
        assert_eq!(carved_facing(0.0, 2), "north");
        assert_eq!(carved_facing(0.0, 5), "east");
        assert_eq!(facing_vector("north"), (0.0, -1.0));
        assert_eq!(facing_vector("east"), (1.0, 0.0));
    }
}
