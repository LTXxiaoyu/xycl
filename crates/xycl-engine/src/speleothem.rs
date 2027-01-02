use xycl_game::world::World;
use xycl_render::blockstate::{parse_props, BlockStateTable};

use crate::cauldron;
use crate::connections;
use crate::fluid::FluidKind;
use crate::nature::{NatureOutcome, NatureRng};
use crate::redstone;

pub const TIP_MERGE: usize = 0;
pub const TIP: usize = 1;
pub const FRUSTUM: usize = 2;
pub const MIDDLE: usize = 3;
pub const BASE: usize = 4;
const THICKNESS: [&str; 5] = ["tip_merge", "tip", "frustum", "middle", "base"];
const GROW_PROBABILITY: f32 = 0.011377778;
const DRIP_PROBABILITY: f32 = 0.17578125;
const LAVA_DRIP_PROBABILITY: f32 = 0.05859375;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Dripstone,
    Sulfur,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Dripstone => "minecraft:pointed_dripstone",
            Kind::Sulfur => "minecraft:sulfur_spike",
        }
    }

    fn grow_on(self) -> &'static str {
        match self {
            Kind::Dripstone => "minecraft:dripstone_block",
            Kind::Sulfur => "minecraft:sulfur",
        }
    }

    fn max_growth(self) -> usize {
        match self {
            Kind::Dripstone => 7,
            Kind::Sulfur => 2,
        }
    }

    fn land_sound(self) -> &'static str {
        match self {
            Kind::Dripstone => "minecraft:block.pointed_dripstone.land",
            Kind::Sulfur => "minecraft:block.sulfur_spike.land",
        }
    }
}

pub fn kind_of(name: &str) -> Option<Kind> {
    match name {
        "minecraft:pointed_dripstone" => Some(Kind::Dripstone),
        "minecraft:sulfur_spike" => Some(Kind::Sulfur),
        _ => None,
    }
}

pub fn is_speleothem(name: &str) -> bool {
    kind_of(name).is_some()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Info {
    pub kind: Kind,
    pub up: bool,
    pub thickness: usize,
    pub waterlogged: bool,
}

pub fn info(table: &BlockStateTable, state: u32) -> Option<Info> {
    let kind = kind_of(table.block_name(state)?)?;
    let props = parse_props(table.variant_key(state));
    let up = *props.get("vertical_direction")? == "up";
    let thickness_value = *props.get("thickness")?;
    let thickness = THICKNESS.iter().position(|value| *value == thickness_value)?;
    let waterlogged = *props.get("waterlogged").unwrap_or(&"false") == "true";
    Some(Info { kind, up, thickness, waterlogged })
}

pub fn state_for(table: &BlockStateTable, kind: Kind, up: bool, thickness: usize, waterlogged: bool) -> Option<u32> {
    table.find_state(
        kind.name(),
        &[
            ("thickness", *THICKNESS.get(thickness)?),
            ("vertical_direction", if up { "up" } else { "down" }),
            ("waterlogged", if waterlogged { "true" } else { "false" }),
        ],
    )
}

fn water_source(table: &BlockStateTable, state: u32) -> bool {
    match table.block_name(state) {
        Some("minecraft:water") => parse_props(table.variant_key(state)).get("level").copied() == Some("0"),
        Some(_) => parse_props(table.variant_key(state)).get("waterlogged").copied() == Some("true"),
        None => false,
    }
}

fn has_fluid(table: &BlockStateTable, state: u32) -> bool {
    matches!(table.block_name(state), Some("minecraft:water") | Some("minecraft:lava"))
        || parse_props(table.variant_key(state)).get("waterlogged").copied() == Some("true")
}

fn is_air(table: &BlockStateTable, state: u32) -> bool {
    table.block_name(state) == Some("minecraft:air")
}

fn is_tip(inf: Info, include_merged: bool) -> bool {
    inf.thickness == TIP || (include_merged && inf.thickness == TIP_MERGE)
}

fn valid_placement(world: &World, table: &BlockStateTable, solids: &[bool], kind: Kind, pos: [i32; 3], up: bool) -> bool {
    let behind_y = pos[1] + if up { -1 } else { 1 };
    let behind = world.block_state(pos[0], behind_y, pos[2]);
    if connections::sturdy(world, solids, table, behind) {
        return true;
    }
    matches!(info(table, behind), Some(other) if other.kind == kind && other.up == up)
}

pub fn can_survive(world: &World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], state: u32) -> bool {
    match info(table, state) {
        Some(inf) => valid_placement(world, table, solids, inf.kind, pos, inf.up),
        None => false,
    }
}

fn thickness_at(world: &World, table: &BlockStateTable, kind: Kind, pos: [i32; 3], up: bool, merge: bool) -> usize {
    let dir = if up { 1 } else { -1 };
    let front = info(table, world.block_state(pos[0], pos[1] + dir, pos[2]));
    if let Some(other) = front {
        if other.kind == kind && other.up != up {
            return if merge || other.thickness == TIP_MERGE { TIP_MERGE } else { TIP };
        }
    }
    let Some(other) = front.filter(|other| other.kind == kind && other.up == up) else {
        return TIP;
    };
    if other.thickness == TIP || other.thickness == TIP_MERGE {
        return FRUSTUM;
    }
    let behind = info(table, world.block_state(pos[0], pos[1] - dir, pos[2]));
    if matches!(behind, Some(b) if b.kind == kind && b.up == up) {
        MIDDLE
    } else {
        BASE
    }
}

fn scheduled(world: &World, pos: [i32; 3]) -> bool {
    world.scheduled_ticks.iter().any(|(_, p)| *p == pos)
}

pub fn placement_state(
    world: &World,
    table: &BlockStateTable,
    solids: &[bool],
    item: &str,
    pos: [i32; 3],
    pitch: f32,
    secondary_use: bool,
    waterlogged: bool,
) -> Option<u32> {
    let kind = kind_of(item)?;
    let try_dir = |up: bool, world: &World| -> Option<u32> {
        if !valid_placement(world, table, solids, kind, pos, up) {
            return None;
        }
        let thickness = thickness_at(world, table, kind, pos, up, !secondary_use);
        state_for(table, kind, up, thickness, waterlogged)
    };
    let default_up = pitch >= 0.0;
    try_dir(default_up, world).or_else(|| try_dir(!default_up, world))
}

pub fn update_shape(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], state: u32, neighbor_dy: i32) -> Option<u32> {
    let inf = info(table, state)?;
    if neighbor_dy != 1 && neighbor_dy != -1 {
        return None;
    }
    if !inf.up && scheduled(world, pos) {
        return None;
    }
    let opposite = if inf.up { -1 } else { 1 };
    if neighbor_dy == opposite && !valid_placement(world, table, solids, inf.kind, pos, inf.up) {
        redstone::schedule(world, pos, if inf.up { 1 } else { 2 });
        return None;
    }
    let next = thickness_at(world, table, inf.kind, pos, inf.up, inf.thickness == TIP_MERGE);
    if next == inf.thickness {
        return None;
    }
    state_for(table, inf.kind, inf.up, next, inf.waterlogged)
}

pub fn neighbor_update(world: &mut World, table: &BlockStateTable, solids: &[bool], seeds: &[(i32, i32, i32)]) -> Vec<(i32, i32, i32, u32)> {
    let mut changes: Vec<(i32, i32, i32, u32)> = Vec::new();
    let mut pending: Vec<[i32; 3]> = seeds.iter().map(|&(x, y, z)| [x, y, z]).collect();
    for _ in 0..4 {
        let mut next: Vec<[i32; 3]> = Vec::new();
        for seed in pending.drain(..) {
            for offset in [-1, 1] {
                let pos = [seed[0], seed[1] + offset, seed[2]];
                let state = world.block_state(pos[0], pos[1], pos[2]);
                let Some(inf) = info(table, state) else { continue; };
                let Some(next_state) = update_shape(world, table, solids, pos, state, -offset) else { continue; };
                if world.set_block_state(pos[0], pos[1], pos[2], next_state) {
                    changes.push((pos[0], pos[1], pos[2], next_state));
                    next.push(pos);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        pending = next;
    }
    changes
}

fn is_stalactite_start(world: &World, table: &BlockStateTable, pos: [i32; 3], inf: Info) -> bool {
    if inf.up {
        return false;
    }
    table.block_name(world.block_state(pos[0], pos[1] + 1, pos[2])) != Some(inf.kind.name())
}

fn find_tip(world: &World, table: &BlockStateTable, kind: Kind, pos: [i32; 3], max_len: usize, include_merged: bool) -> Option<[i32; 3]> {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let inf = info(table, state)?;
    if inf.kind != kind {
        return None;
    }
    if is_tip(inf, include_merged) {
        return Some(pos);
    }
    let dir = if inf.up { 1 } else { -1 };
    let mut p = pos;
    for _ in 1..max_len {
        p[1] += dir;
        let st = world.block_state(p[0], p[1], p[2]);
        let Some(other) = info(table, st) else { return None; };
        if other.kind != kind || other.up != inf.up {
            return None;
        }
        if is_tip(other, include_merged) {
            return Some(p);
        }
    }
    None
}

fn can_tip_grow(world: &World, table: &BlockStateTable, kind: Kind, inf: Info, tip_pos: [i32; 3]) -> bool {
    let grow_pos = [tip_pos[0], tip_pos[1] + if inf.up { 1 } else { -1 }, tip_pos[2]];
    let state = world.block_state(grow_pos[0], grow_pos[1], grow_pos[2]);
    if has_fluid(table, state) {
        return false;
    }
    if is_air(table, state) {
        return true;
    }
    matches!(info(table, state), Some(other) if other.kind == kind && is_tip(other, false) && other.up != inf.up)
}

fn create_speleothem(world: &mut World, table: &BlockStateTable, out: &mut NatureOutcome, kind: Kind, pos: [i32; 3], up: bool, thickness: usize) {
    let target = world.block_state(pos[0], pos[1], pos[2]);
    let waterlogged = water_source(table, target);
    if let Some(state) = state_for(table, kind, up, thickness, waterlogged) {
        if world.set_block_state(pos[0], pos[1], pos[2], state) {
            out.changes.push((pos[0], pos[1], pos[2], state));
        }
    }
}

fn create_merged_tips(world: &mut World, table: &BlockStateTable, out: &mut NatureOutcome, kind: Kind, existing_up: bool, tip_pos: [i32; 3]) {
    let (stalagmite_pos, stalactite_pos) = if existing_up {
        (tip_pos, [tip_pos[0], tip_pos[1] + 1, tip_pos[2]])
    } else {
        ([tip_pos[0], tip_pos[1] - 1, tip_pos[2]], tip_pos)
    };
    create_speleothem(world, table, out, kind, stalactite_pos, false, TIP_MERGE);
    create_speleothem(world, table, out, kind, stalagmite_pos, true, TIP_MERGE);
}

fn grow(world: &mut World, table: &BlockStateTable, out: &mut NatureOutcome, kind: Kind, from: [i32; 3], up: bool) {
    let target = [from[0], from[1] + if up { 1 } else { -1 }, from[2]];
    let existing = world.block_state(target[0], target[1], target[2]);
    if let Some(other) = info(table, existing) {
        if other.kind == kind && is_tip(other, false) && other.up != up {
            create_merged_tips(world, table, out, kind, other.up, target);
            return;
        }
    }
    if is_air(table, existing) || table.block_name(existing) == Some("minecraft:water") {
        create_speleothem(world, table, out, kind, target, up, TIP);
    }
}

fn can_drip_through(table: &BlockStateTable, solids: &[bool], state: u32) -> bool {
    if is_air(table, state) {
        return true;
    }
    if solids.get(state as usize).copied().unwrap_or(false) {
        return false;
    }
    !has_fluid(table, state)
}

fn grow_stalagmite_below(world: &mut World, table: &BlockStateTable, solids: &[bool], out: &mut NatureOutcome, kind: Kind, from: [i32; 3]) {
    let mut pos = from;
    for _ in 0..10 {
        pos[1] -= 1;
        let state = world.block_state(pos[0], pos[1], pos[2]);
        if has_fluid(table, state) {
            return;
        }
        if let Some(other) = info(table, state) {
            if other.kind == kind && other.up && is_tip(other, false) && can_tip_grow(world, table, kind, other, pos) {
                grow(world, table, out, kind, pos, true);
                return;
            }
        }
        let valid = valid_placement(world, table, solids, kind, pos, true);
        if valid {
            let below_water = table.block_name(world.block_state(pos[0], pos[1] - 1, pos[2])) == Some("minecraft:water");
            if !below_water {
                grow(world, table, out, kind, [pos[0], pos[1] - 1, pos[2]], true);
                return;
            }
        }
        if kind == Kind::Dripstone && !can_drip_through(table, solids, state) {
            return;
        }
    }
}

fn grow_if_possible(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], inf: Info, rng: &mut NatureRng, out: &mut NatureOutcome) {
    let above = world.block_state(pos[0], pos[1] + 1, pos[2]);
    if table.block_name(above) != Some(inf.kind.grow_on()) {
        return;
    }
    if inf.kind == Kind::Dripstone && !water_source(table, world.block_state(pos[0], pos[1] + 2, pos[2])) {
        return;
    }
    let Some(tip_pos) = find_tip(world, table, inf.kind, pos, inf.kind.max_growth(), false) else { return; };
    let tip_state = world.block_state(tip_pos[0], tip_pos[1], tip_pos[2]);
    let Some(tip_inf) = info(table, tip_state) else { return; };
    if tip_inf.up || tip_inf.thickness != TIP || tip_inf.waterlogged {
        return;
    }
    if !can_tip_grow(world, table, inf.kind, tip_inf, tip_pos) {
        return;
    }
    let direction = rng.next_u32() % 2;
    if direction == 0 {
        grow_stalagmite_below(world, table, solids, out, inf.kind, tip_pos);
    } else {
        grow(world, table, out, inf.kind, tip_pos, false);
    }
}

fn fluid_above_stalactite(world: &World, table: &BlockStateTable, tip_pos: [i32; 3]) -> Option<(FluidKind, [i32; 3], u32)> {
    let state = world.block_state(tip_pos[0], tip_pos[1], tip_pos[2]);
    let inf = info(table, state)?;
    if inf.up {
        return None;
    }
    let mut root: Option<[i32; 3]> = None;
    for step in 1..11 {
        let y = tip_pos[1] + step;
        let st = world.block_state(tip_pos[0], y, tip_pos[2]);
        if table.block_name(st) != Some(inf.kind.name()) {
            root = Some([tip_pos[0], y, tip_pos[2]]);
            break;
        }
        match info(table, st) {
            Some(other) if !other.up => {}
            _ => break,
        }
    }
    let root = root?;
    let above = [root[0], root[1] + 1, root[2]];
    let above_state = world.block_state(above[0], above[1], above[2]);
    if table.block_name(above_state) == Some("minecraft:mud") {
        return Some((FluidKind::Water, above, above_state));
    }
    let fluid = match table.block_name(above_state)? {
        "minecraft:water" => FluidKind::Water,
        "minecraft:lava" => FluidKind::Lava,
        _ => return None,
    };
    let source = parse_props(table.variant_key(above_state)).get("level").copied() == Some("0")
        || parse_props(table.variant_key(above_state)).get("waterlogged").copied() == Some("true");
    if !source {
        return None;
    }
    Some((fluid, above, above_state))
}

fn find_fillable_cauldron_below(world: &World, table: &BlockStateTable, solids: &[bool], tip_pos: [i32; 3], fluid: FluidKind) -> Option<[i32; 3]> {
    for step in 1..11 {
        let pos = [tip_pos[0], tip_pos[1] - step, tip_pos[2]];
        let state = world.block_state(pos[0], pos[1], pos[2]);
        if let Some(name) = table.block_name(state) {
            if cauldron::is_cauldron(name) {
                let accepts = match name {
                    "minecraft:cauldron" => true,
                    "minecraft:water_cauldron" => fluid == FluidKind::Water,
                    _ => false,
                };
                if accepts {
                    return Some(pos);
                }
            }
        }
        if !can_drip_through(table, solids, state) {
            return None;
        }
    }
    None
}

fn find_tip_above_cauldron(world: &World, table: &BlockStateTable, solids: &[bool], cauldron_pos: [i32; 3]) -> Option<[i32; 3]> {
    for step in 1..11 {
        let pos = [cauldron_pos[0], cauldron_pos[1] + step, cauldron_pos[2]];
        let state = world.block_state(pos[0], pos[1], pos[2]);
        if let Some(inf) = info(table, state) {
            if inf.kind == Kind::Dripstone && !inf.up && inf.thickness == TIP && !inf.waterlogged {
                return Some(pos);
            }
        }
        if !can_drip_through(table, solids, state) {
            return None;
        }
    }
    None
}

fn maybe_transfer_fluid(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], inf: Info, roll: f32, out: &mut NatureOutcome) {
    if roll > DRIP_PROBABILITY || !is_stalactite_start(world, table, pos, inf) {
        return;
    }
    let Some((fluid, fluid_pos, source_state)) = fluid_above_stalactite(world, table, pos) else { return; };
    let probability = if fluid == FluidKind::Water { DRIP_PROBABILITY } else { LAVA_DRIP_PROBABILITY };
    if roll >= probability {
        return;
    }
    if find_tip(world, table, inf.kind, pos, 11, false).is_none() {
        return;
    }
    if table.block_name(source_state) == Some("minecraft:mud") && fluid == FluidKind::Water {
        if let Some(clay) = table.find_state("minecraft:clay", &[]) {
            if world.set_block_state(fluid_pos[0], fluid_pos[1], fluid_pos[2], clay) {
                out.changes.push((fluid_pos[0], fluid_pos[1], fluid_pos[2], clay));
            }
        }
        return;
    }
    let Some(tip) = find_tip(world, table, inf.kind, pos, 11, false) else { return; };
    let Some(cauldron_pos) = find_fillable_cauldron_below(world, table, solids, tip, fluid) else { return; };
    let delay = (50 + (tip[1] - cauldron_pos[1]).max(0)) as u64;
    redstone::schedule(world, cauldron_pos, delay);
}

pub fn random_tick(world: &mut World, table: &BlockStateTable, solids: &[bool], pos: [i32; 3], rng: &mut NatureRng, out: &mut NatureOutcome) -> bool {
    let state = world.block_state(pos[0], pos[1], pos[2]);
    let Some(inf) = info(table, state) else { return false; };
    if inf.kind == Kind::Dripstone {
        let roll = rng.next_f32();
        maybe_transfer_fluid(world, table, solids, pos, inf, roll, out);
    }
    let roll = rng.next_f32();
    if roll < GROW_PROBABILITY && !inf.up {
        if table.block_name(world.block_state(pos[0], pos[1] + 1, pos[2])) != Some(inf.kind.name()) {
            grow_if_possible(world, table, solids, pos, inf, rng, out);
        }
    }
    true
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub bounds: [[f64; 3]; 2],
    pub damage: f32,
}

#[derive(Default, Debug)]
pub struct DueOutcome {
    pub changes: Vec<([i32; 3], u32)>,
    pub drops: Vec<([i32; 3], u32)>,
    pub hits: Vec<Hit>,
    pub sounds: Vec<([i32; 3], &'static str)>,
}

fn replaceable(table: &BlockStateTable, solids: &[bool], state: u32) -> bool {
    if is_air(table, state) {
        return true;
    }
    if matches!(table.block_name(state), Some("minecraft:water") | Some("minecraft:lava")) {
        return true;
    }
    !solids.get(state as usize).copied().unwrap_or(false) && !has_fluid(table, state)
}

pub fn process_due(world: &mut World, table: &BlockStateTable, solids: &[bool], raining: bool) -> DueOutcome {
    let mut out = DueOutcome::default();
    let speleo: Vec<[i32; 3]> = std::mem::take(&mut world.speleothem_due);
    let cauldrons: Vec<[i32; 3]> = std::mem::take(&mut world.cauldron_due);
    for pos in speleo {
        let state = world.block_state(pos[0], pos[1], pos[2]);
        let Some(inf) = info(table, state) else { continue; };
        if inf.up {
            if !can_survive(world, table, solids, pos, state) {
                if world.set_block_state(pos[0], pos[1], pos[2], 0) {
                    out.changes.push((pos, 0));
                    out.drops.push((pos, state));
                }
            }
            continue;
        }
        let mut p = pos;
        let mut cells: Vec<([i32; 3], u32, Info)> = Vec::new();
        loop {
            let st = world.block_state(p[0], p[1], p[2]);
            let Some(other) = info(table, st) else { break; };
            if other.kind != inf.kind || other.up {
                break;
            }
            cells.push((p, st, other));
            if is_tip(other, true) {
                break;
            }
            p[1] -= 1;
        }
        let Some(&(tip_pos, _, _)) = cells.last() else { continue; };
        let size = (1 + pos[1] - tip_pos[1]).max(6) as f32;
        let mut landing = tip_pos;
        loop {
            let cell = world.block_state(landing[0], landing[1], landing[2]);
            if !replaceable(table, solids, cell) {
                break;
            }
            let below = world.block_state(landing[0], landing[1] - 1, landing[2]);
            if solids.get(below as usize).copied().unwrap_or(false) && !has_fluid(table, below) {
                break;
            }
            if landing[1] <= -64 {
                break;
            }
            landing[1] -= 1;
        }
        for (cell_pos, cell_state, _) in &cells {
            if world.set_block_state(cell_pos[0], cell_pos[1], cell_pos[2], 0) {
                out.changes.push((*cell_pos, 0));
                out.drops.push((*cell_pos, *cell_state));
            }
        }
        let fall_distance = (tip_pos[1] - landing[1]).max(0) as f32;
        let fall_ticks = (fall_distance - 1.0).ceil().max(0.0);
        let damage = (fall_ticks * size).floor().min(40.0);
        let bounds = [
            [landing[0] as f64, landing[1] as f64, landing[2] as f64],
            [landing[0] as f64 + 1.0, landing[1] as f64 + 1.0, landing[2] as f64 + 1.0],
        ];
        out.hits.push(Hit { bounds, damage });
        out.sounds.push((landing, inf.kind.land_sound()));
    }
    for pos in cauldrons {
        let Some(tip) = find_tip_above_cauldron(world, table, solids, pos) else { continue; };
        let Some((fluid, _, _)) = fluid_above_stalactite(world, table, tip) else { continue; };
        let state = world.block_state(pos[0], pos[1], pos[2]);
        let Some(name) = table.block_name(state) else { continue; };
        let next = match name {
            "minecraft:cauldron" => match fluid {
                FluidKind::Water => table.find_state("minecraft:water_cauldron", &[("level", "1")]),
                FluidKind::Lava => table.find_state("minecraft:lava_cauldron", &[]),
            },
            "minecraft:water_cauldron" => {
                if fluid == FluidKind::Water && raining {
                    let level = parse_props(table.variant_key(state)).get("level").copied().and_then(|v| v.parse::<u8>().ok()).unwrap_or(1);
                    if level < 3 {
                        let next_level = (level + 1).to_string();
                        table.state_with(state, &[("level", next_level.as_str())])
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(next) = next {
            if world.set_block_state(pos[0], pos[1], pos[2], next) {
                out.changes.push((pos, next));
                out.sounds.push((pos, if fluid == FluidKind::Water { "minecraft:block.pointed_dripstone.drip_water_into_cauldron" } else { "minecraft:block.pointed_dripstone.drip_lava_into_cauldron" }));
            }
        }
    }
    out
}
pub fn stalagmite_fall_damage(drop: f64) -> f32 {
    if !drop.is_finite() { return 0.0; }
    (((drop + 2.5 + 1.0e-6 - 3.0) * 2.0).floor() as f32).max(0.0)
}
