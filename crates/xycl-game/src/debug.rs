//! Debug subscription payloads (26.4): the four clientbound debug value/event packets.
//!
//! The server only sends these to operators that subscribed through
//! `ServerboundDebugSubscriptionRequest` (serverbound id 23). The wire value codecs
//! mirror the 26.4 `DebugSubscription` registry, whose ids are fixed by registration
//! order in `DebugSubscriptions`.
use std::collections::HashSet;

use crate::error::{Error, Result};
use crate::io::Reader;

const MAX_ELEMENTS: i32 = 65536;

pub const SUB_DEDICATED_SERVER_TICK_TIME: i32 = 0;
pub const SUB_BEES: i32 = 1;
pub const SUB_BRAINS: i32 = 2;
pub const SUB_BREEZES: i32 = 3;
pub const SUB_GOAL_SELECTORS: i32 = 4;
pub const SUB_ENTITY_PATHS: i32 = 5;
pub const SUB_ENTITY_BLOCK_INTERSECTIONS: i32 = 6;
pub const SUB_BEE_HIVES: i32 = 7;
pub const SUB_POIS: i32 = 8;
pub const SUB_REDSTONE_WIRE_ORIENTATIONS: i32 = 9;
pub const SUB_VILLAGE_SECTIONS: i32 = 10;
pub const SUB_RAIDS: i32 = 11;
pub const SUB_STRUCTURES: i32 = 12;
pub const SUB_GAME_EVENT_LISTENERS: i32 = 13;
pub const SUB_NEIGHBOR_UPDATES: i32 = 14;
pub const SUB_GAME_EVENTS: i32 = 15;

/// Registry name for a debug subscription id, if it exists.
pub fn subscription_name(id: i32) -> Option<&'static str> {
    Some(match id {
        SUB_DEDICATED_SERVER_TICK_TIME => "minecraft:dedicated_server_tick_time",
        SUB_BEES => "minecraft:bees",
        SUB_BRAINS => "minecraft:brains",
        SUB_BREEZES => "minecraft:breezes",
        SUB_GOAL_SELECTORS => "minecraft:goal_selectors",
        SUB_ENTITY_PATHS => "minecraft:entity_paths",
        SUB_ENTITY_BLOCK_INTERSECTIONS => "minecraft:entity_block_intersections",
        SUB_BEE_HIVES => "minecraft:bee_hives",
        SUB_POIS => "minecraft:pois",
        SUB_REDSTONE_WIRE_ORIENTATIONS => "minecraft:redstone_wire_orientations",
        SUB_VILLAGE_SECTIONS => "minecraft:village_sections",
        SUB_RAIDS => "minecraft:raids",
        SUB_STRUCTURES => "minecraft:structures",
        SUB_GAME_EVENT_LISTENERS => "minecraft:game_event_listeners",
        SUB_NEIGHBOR_UPDATES => "minecraft:neighbor_updates",
        SUB_GAME_EVENTS => "minecraft:game_events",
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugBeeInfo {
    pub hive_pos: Option<[i32; 3]>,
    pub flower_pos: Option<[i32; 3]>,
    pub travel_ticks: i32,
    pub blacklisted_hives: Vec<[i32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugBrainDump {
    pub name: String,
    pub profession: String,
    pub xp: i32,
    pub health: f32,
    pub max_health: f32,
    pub inventory: String,
    pub wants_golem: bool,
    pub anger_level: i32,
    pub activities: Vec<String>,
    pub behaviors: Vec<String>,
    pub memories: Vec<String>,
    pub gossips: Vec<String>,
    pub pois: Vec<[i32; 3]>,
    pub potential_pois: Vec<[i32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugBreezeInfo {
    pub attack_target: Option<i32>,
    pub jump_target: Option<[i32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugGoal {
    pub priority: i32,
    pub running: bool,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugNode {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub walked_distance: f32,
    pub cost_malus: f32,
    pub closed: bool,
    pub path_type: i32,
    pub f: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugPathInfo {
    pub reached: bool,
    pub next_node_index: i32,
    pub target: [i32; 3],
    pub nodes: Vec<DebugNode>,
    pub open_set: Vec<DebugNode>,
    pub closed_set: Vec<DebugNode>,
    pub target_nodes: Vec<DebugNode>,
    pub max_node_distance: f32,
    pub stuck_countdown: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugHiveInfo {
    pub block_type: i32,
    pub occupant_count: i32,
    pub honey_level: i32,
    pub sedated: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugPoiInfo {
    pub pos: [i32; 3],
    pub poi_type: i32,
    pub free_ticket_count: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugBox {
    pub min: [i32; 3],
    pub max: [i32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugStructurePiece {
    pub bounding_box: DebugBox,
    pub is_start: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugStructureInfo {
    pub bounding_box: DebugBox,
    pub pieces: Vec<DebugStructurePiece>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugGameEventListenerInfo {
    pub listener_radius: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugGameEventInfo {
    pub event: i32,
    pub pos: [f64; 3],
}

/// Decoded value of a debug subscription, keyed by the subscription registry id.
#[derive(Clone, Debug, PartialEq)]
pub enum DebugValue {
    Bee(DebugBeeInfo),
    Brain(DebugBrainDump),
    Breeze(DebugBreezeInfo),
    Goals(Vec<DebugGoal>),
    Path(DebugPathInfo),
    BlockIntersection(i32),
    Hive(DebugHiveInfo),
    Poi(DebugPoiInfo),
    Orientation(i32),
    VillageSection,
    RaidPositions(Vec<[i32; 3]>),
    Structures(Vec<DebugStructureInfo>),
    EventListener(DebugGameEventListenerInfo),
    NeighborUpdate([i32; 3]),
    GameEvent(DebugGameEventInfo),
}

/// `DebugSubscription.Update`: subscription id, optional value (false removes the entry).
#[derive(Clone, Debug, PartialEq)]
pub struct DebugUpdate {
    pub subscription: i32,
    pub value: Option<DebugValue>,
}

/// `DebugSubscription.Event`: subscription id and an always-present value.
#[derive(Clone, Debug, PartialEq)]
pub struct DebugEvent {
    pub subscription: i32,
    pub value: DebugValue,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugBlockValue {
    pub pos: [i32; 3],
    pub update: DebugUpdate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugChunkValue {
    pub chunk_x: i32,
    pub chunk_z: i32,
    pub update: DebugUpdate,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DebugEntityValue {
    pub entity_id: i32,
    pub update: DebugUpdate,
}

/// Decode a ClientboundDebugBlockValuePacket body (BlockPos + Update).
pub fn decode_block_value(r: &mut Reader<'_>) -> Result<DebugBlockValue> {
    let pos = read_block_pos(r)?;
    let update = decode_update(r)?;
    Ok(DebugBlockValue { pos, update })
}

/// Decode a ClientboundDebugChunkValuePacket body (ChunkPos + Update).
pub fn decode_chunk_value(r: &mut Reader<'_>) -> Result<DebugChunkValue> {
    let packed = r.read_i64()?;
    let chunk_x = packed as i32;
    let chunk_z = (packed >> 32) as i32;
    let update = decode_update(r)?;
    Ok(DebugChunkValue { chunk_x, chunk_z, update })
}

/// Decode a ClientboundDebugEntityValuePacket body (VarInt entity id + Update).
pub fn decode_entity_value(r: &mut Reader<'_>) -> Result<DebugEntityValue> {
    let entity_id = r.read_varint()?;
    let update = decode_update(r)?;
    Ok(DebugEntityValue { entity_id, update })
}

/// Decode a ClientboundDebugEventPacket body (Event).
pub fn decode_event(r: &mut Reader<'_>) -> Result<DebugEvent> {
    let subscription = r.read_varint()?;
    check_subscription(subscription)?;
    let value = decode_value(subscription, r)?;
    Ok(DebugEvent { subscription, value })
}

/// Decode a DebugSubscription.Update: id, boolean present, then the subscription's value codec.
pub fn decode_update(r: &mut Reader<'_>) -> Result<DebugUpdate> {
    let subscription = r.read_varint()?;
    check_subscription(subscription)?;
    let present = r.read_bool()?;
    let value = if present { Some(decode_value(subscription, r)?) } else { None };
    Ok(DebugUpdate { subscription, value })
}

fn check_subscription(id: i32) -> Result<()> {
    if id == SUB_DEDICATED_SERVER_TICK_TIME {
        // The idle-time subscription has no value codec; 26.4 cannot encode an Update/Event for it.
        return Err(Error::Protocol("debug subscription 0 has no value codec".into()));
    }
    if !(SUB_BEES..=SUB_GAME_EVENTS).contains(&id) {
        return Err(Error::Protocol(format!("unknown debug subscription id {id}")));
    }
    Ok(())
}

fn decode_value(id: i32, r: &mut Reader<'_>) -> Result<DebugValue> {
    Ok(match id {
        SUB_BEES => DebugValue::Bee(DebugBeeInfo {
            hive_pos: read_optional_block_pos(r)?,
            flower_pos: read_optional_block_pos(r)?,
            travel_ticks: r.read_varint()?,
            blacklisted_hives: read_block_pos_list(r)?,
        }),
        SUB_BRAINS => DebugValue::Brain(DebugBrainDump {
            name: r.read_utf(32767)?,
            profession: r.read_utf(32767)?,
            xp: r.read_i32()?,
            health: r.read_f32()?,
            max_health: r.read_f32()?,
            inventory: r.read_utf(32767)?,
            wants_golem: r.read_bool()?,
            anger_level: r.read_i32()?,
            activities: read_string_list(r)?,
            behaviors: read_string_list(r)?,
            memories: read_string_list(r)?,
            gossips: read_string_list(r)?,
            pois: read_block_pos_set(r)?,
            potential_pois: read_block_pos_set(r)?,
        }),
        SUB_BREEZES => DebugValue::Breeze(DebugBreezeInfo {
            attack_target: read_optional_varint(r)?,
            jump_target: read_optional_block_pos(r)?,
        }),
        SUB_GOAL_SELECTORS => {
            let count = read_count(r)?;
            let mut goals = Vec::with_capacity(count);
            for _ in 0..count {
                goals.push(DebugGoal {
                    priority: r.read_varint()?,
                    running: r.read_bool()?,
                    name: r.read_utf(255)?,
                });
            }
            DebugValue::Goals(goals)
        }
        SUB_ENTITY_PATHS => {
            let reached = r.read_bool()?;
            let next_node_index = r.read_i32()?;
            let target = read_block_pos(r)?;
            let nodes = read_node_list(r)?;
            let open_set = read_node_list(r)?;
            let closed_set = read_node_list(r)?;
            let target_nodes = read_node_list(r)?;
            let max_node_distance = r.read_f32()?;
            let stuck_countdown = r.read_varint()?;
            DebugValue::Path(DebugPathInfo {
                reached,
                next_node_index,
                target,
                nodes,
                open_set,
                closed_set,
                target_nodes,
                max_node_distance,
                stuck_countdown,
            })
        }
        SUB_ENTITY_BLOCK_INTERSECTIONS => DebugValue::BlockIntersection(r.read_varint()?),
        SUB_BEE_HIVES => DebugValue::Hive(DebugHiveInfo {
            block_type: r.read_varint()?,
            occupant_count: r.read_varint()?,
            honey_level: r.read_varint()?,
            sedated: r.read_bool()?,
        }),
        SUB_POIS => DebugValue::Poi(DebugPoiInfo {
            pos: read_block_pos(r)?,
            poi_type: r.read_varint()?,
            free_ticket_count: r.read_varint()?,
        }),
        SUB_REDSTONE_WIRE_ORIENTATIONS => DebugValue::Orientation(r.read_varint()?),
        SUB_VILLAGE_SECTIONS => {
            // Unit.STREAM_CODEC consumes nothing.
            DebugValue::VillageSection
        }
        SUB_RAIDS => DebugValue::RaidPositions(read_block_pos_list(r)?),
        SUB_STRUCTURES => {
            let count = read_count(r)?;
            let mut structures = Vec::with_capacity(count);
            for _ in 0..count {
                let bounding_box = read_box(r)?;
                let pieces = read_count(r)?;
                let mut list = Vec::with_capacity(pieces);
                for _ in 0..pieces {
                    list.push(DebugStructurePiece {
                        bounding_box: read_box(r)?,
                        is_start: r.read_bool()?,
                    });
                }
                structures.push(DebugStructureInfo { bounding_box, pieces: list });
            }
            DebugValue::Structures(structures)
        }
        SUB_GAME_EVENT_LISTENERS => DebugValue::EventListener(DebugGameEventListenerInfo {
            listener_radius: r.read_varint()?,
        }),
        SUB_NEIGHBOR_UPDATES => DebugValue::NeighborUpdate(read_block_pos(r)?),
        SUB_GAME_EVENTS => DebugValue::GameEvent(DebugGameEventInfo {
            event: r.read_varint()?,
            pos: [r.read_f64()?, r.read_f64()?, r.read_f64()?],
        }),
        _ => return Err(Error::Protocol(format!("unknown debug subscription id {id}"))),
    })
}

fn read_count(r: &mut Reader<'_>) -> Result<usize> {
    let count = r.read_varint()?;
    if !(0..=MAX_ELEMENTS).contains(&count) {
        return Err(Error::Protocol(format!("bad debug list count {count}")));
    }
    Ok(count as usize)
}

fn pack_block_pos([x, y, z]: [i32; 3]) -> i64 {
    ((x as i64 & 0x3FF_FFFF) << 38) | ((z as i64 & 0x3FF_FFFF) << 12) | (y as i64 & 0xFFF)
}

fn unpack_block_pos(packed: i64) -> [i32; 3] {
    [(packed >> 38) as i32, (packed << 52 >> 52) as i32, (packed << 26 >> 38) as i32]
}

fn read_block_pos(r: &mut Reader<'_>) -> Result<[i32; 3]> {
    Ok(unpack_block_pos(r.read_i64()?))
}

fn read_optional_block_pos(r: &mut Reader<'_>) -> Result<Option<[i32; 3]>> {
    Ok(if r.read_bool()? { Some(read_block_pos(r)?) } else { None })
}

fn read_optional_varint(r: &mut Reader<'_>) -> Result<Option<i32>> {
    Ok(if r.read_bool()? { Some(r.read_varint()?) } else { None })
}

fn read_block_pos_list(r: &mut Reader<'_>) -> Result<Vec<[i32; 3]>> {
    let count = read_count(r)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count { out.push(read_block_pos(r)?); }
    Ok(out)
}

fn read_block_pos_set(r: &mut Reader<'_>) -> Result<Vec<[i32; 3]>> {
    let list = read_block_pos_list(r)?;
    let mut seen = HashSet::new();
    Ok(list.into_iter().filter(|p| seen.insert(*p)).collect())
}

fn read_string_list(r: &mut Reader<'_>) -> Result<Vec<String>> {
    let count = read_count(r)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count { out.push(r.read_utf(32767)?); }
    Ok(out)
}

fn read_node_list(r: &mut Reader<'_>) -> Result<Vec<DebugNode>> {
    let count = read_count(r)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(DebugNode {
            x: r.read_i32()?,
            y: r.read_i32()?,
            z: r.read_i32()?,
            walked_distance: r.read_f32()?,
            cost_malus: r.read_f32()?,
            closed: r.read_bool()?,
            path_type: r.read_varint()?,
            f: r.read_f32()?,
        });
    }
    Ok(out)
}

fn read_box(r: &mut Reader<'_>) -> Result<DebugBox> {
    Ok(DebugBox { min: read_block_pos(r)?, max: read_block_pos(r)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn write_block_pos(w: &mut Writer, pos: [i32; 3]) { w.i64(pack_block_pos(pos)); }

    fn write_node(w: &mut Writer, x: i32, y: i32, z: i32) {
        w.i32(x); w.i32(y); w.i32(z);
        w.f32(1.5); w.f32(0.25); w.bool(true); w.varint(2); w.f32(9.0);
    }

    fn node(x: i32, y: i32, z: i32) -> DebugNode {
        DebugNode {
            x, y, z,
            walked_distance: 1.5,
            cost_malus: 0.25,
            closed: true,
            path_type: 2,
            f: 9.0,
        }
    }

    fn write_path_body(w: &mut Writer) {
        w.bool(true);
        w.i32(3);
        write_block_pos(w, [10, 64, -2]);
        w.varint(1); write_node(w, 1, 2, 3);
        w.varint(1); write_node(w, 4, 5, 6);
        w.varint(1); write_node(w, 7, 8, 9);
        w.varint(1); write_node(w, 10, 11, 12);
        w.f32(2.5);
        w.varint(40);
    }

    #[test]
    fn debug_update_presence_and_unknown_ids() {
        let mut w = Writer::new();
        w.varint(SUB_NEIGHBOR_UPDATES);
        w.bool(false);
        let bytes = w.into_vec();
        let update = decode_update(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(update, DebugUpdate { subscription: SUB_NEIGHBOR_UPDATES, value: None });

        let mut w = Writer::new();
        w.varint(SUB_NEIGHBOR_UPDATES);
        w.bool(true);
        write_block_pos(&mut w, [1, -2, 3]);
        let bytes = w.into_vec();
        let decoded = decode_update(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(decoded, DebugUpdate {
            subscription: SUB_NEIGHBOR_UPDATES,
            value: Some(DebugValue::NeighborUpdate([1, -2, 3])),
        });
        assert_eq!(subscription_name(SUB_NEIGHBOR_UPDATES), Some("minecraft:neighbor_updates"));
        assert_eq!(subscription_name(16), None);

        for id in [0, 16, -1] {
            let mut w = Writer::new();
            w.varint(id);
            w.bool(false);
            let bytes = w.into_vec();
            assert!(decode_update(&mut Reader::new(&bytes)).is_err(), "id {id}");
        }
        let mut w = Writer::new();
        w.varint(SUB_NEIGHBOR_UPDATES);
        w.bool(true);
        w.varint(3);
        w.varint(MAX_ELEMENTS + 1);
        let bytes = w.into_vec();
        assert!(decode_update(&mut Reader::new(&bytes)).is_err());
    }

    #[test]
    fn debug_simple_values_decode() {
        // bees: optional hive, optional flower, travel ticks, blacklisted hives.
        let mut w = Writer::new();
        w.varint(SUB_BEES); w.bool(true); w.bool(true); write_block_pos(&mut w, [1, 2, 3]);
        w.bool(false); w.varint(12); w.varint(1); write_block_pos(&mut w, [-4, 5, -6]);
        let bytes = w.into_vec();
        let update = decode_update(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(update.value, Some(DebugValue::Bee(DebugBeeInfo {
            hive_pos: Some([1, 2, 3]),
            flower_pos: None,
            travel_ticks: 12,
            blacklisted_hives: vec![[-4, 5, -6]],
        })));

        // breezes: optional attack target, optional jump target.
        let mut w = Writer::new();
        w.varint(SUB_BREEZES); w.bool(true); w.bool(true); w.varint(7); w.bool(true); write_block_pos(&mut w, [1, 2, 3]);
        let bytes = w.into_vec();
        assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(DebugValue::Breeze(DebugBreezeInfo {
            attack_target: Some(7),
            jump_target: Some([1, 2, 3]),
        })));

        // goal_selectors: list of (priority, running, name).
        let mut w = Writer::new();
        w.varint(SUB_GOAL_SELECTORS); w.bool(true); w.varint(1); w.varint(2); w.bool(true); w.utf("goal");
        let bytes = w.into_vec();
        assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(DebugValue::Goals(vec![DebugGoal {
            priority: 2, running: true, name: "goal".into(),
        }])));

        // entity_block_intersections, orientation, village_sections.
        for (id, expected) in [
            (SUB_ENTITY_BLOCK_INTERSECTIONS, DebugValue::BlockIntersection(1)),
            (SUB_REDSTONE_WIRE_ORIENTATIONS, DebugValue::Orientation(12)),
            (SUB_VILLAGE_SECTIONS, DebugValue::VillageSection),
            (SUB_GAME_EVENT_LISTENERS, DebugValue::EventListener(DebugGameEventListenerInfo { listener_radius: 8 })),
        ] {
            let mut w = Writer::new();
            w.varint(id); w.bool(true);
            if id != SUB_VILLAGE_SECTIONS { w.varint(if id == SUB_ENTITY_BLOCK_INTERSECTIONS { 1 } else if id == SUB_REDSTONE_WIRE_ORIENTATIONS { 12 } else { 8 }); }
            let bytes = w.into_vec();
            assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(expected), "id {id}");
        }

        // bee_hives and pois.
        let mut w = Writer::new();
        w.varint(SUB_BEE_HIVES); w.bool(true); w.varint(5); w.varint(2); w.varint(3); w.bool(true);
        let bytes = w.into_vec();
        assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(DebugValue::Hive(DebugHiveInfo {
            block_type: 5, occupant_count: 2, honey_level: 3, sedated: true,
        })));
        let mut w = Writer::new();
        w.varint(SUB_POIS); w.bool(true); write_block_pos(&mut w, [7, 8, 9]); w.varint(4); w.varint(6);
        let bytes = w.into_vec();
        assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(DebugValue::Poi(DebugPoiInfo {
            pos: [7, 8, 9], poi_type: 4, free_ticket_count: 6,
        })));

        // raids: list of block positions.
        let mut w = Writer::new();
        w.varint(SUB_RAIDS); w.bool(true); w.varint(1); write_block_pos(&mut w, [1, 2, 3]);
        let bytes = w.into_vec();
        assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(DebugValue::RaidPositions(vec![[1, 2, 3]])));
    }

    #[test]
    fn debug_brain_path_structure_and_game_event_decode() {
        // brains: mixed scalar/string/list fields.
        let mut w = Writer::new();
        w.varint(SUB_BRAINS); w.bool(true);
        w.utf("Villager"); w.utf("minecraft:farmer");
        w.i32(15); w.f32(20.0); w.f32(20.0); w.utf("[]");
        w.bool(false); w.i32(-1);
        for text in ["a", "b", "c", "d"] { w.varint(1); w.utf(text); }
        w.varint(1); write_block_pos(&mut w, [1, 2, 3]);
        w.varint(0);
        let bytes = w.into_vec();
        let update = decode_update(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(update.value, Some(DebugValue::Brain(DebugBrainDump {
            name: "Villager".into(),
            profession: "minecraft:farmer".into(),
            xp: 15,
            health: 20.0,
            max_health: 20.0,
            inventory: "[]".into(),
            wants_golem: false,
            anger_level: -1,
            activities: vec!["a".into()],
            behaviors: vec!["b".into()],
            memories: vec!["c".into()],
            gossips: vec!["d".into()],
            pois: vec![[1, 2, 3]],
            potential_pois: vec![],
        })));

        // entity_paths: Path.DEBUG_STREAM_CODEC + max node distance + stuck countdown.
        let mut w = Writer::new();
        w.varint(SUB_ENTITY_PATHS); w.bool(true);
        write_path_body(&mut w);
        let bytes = w.into_vec();
        let update = decode_update(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(update.value, Some(DebugValue::Path(DebugPathInfo {
            reached: true,
            next_node_index: 3,
            target: [10, 64, -2],
            nodes: vec![node(1, 2, 3)],
            open_set: vec![node(4, 5, 6)],
            closed_set: vec![node(7, 8, 9)],
            target_nodes: vec![node(10, 11, 12)],
            max_node_distance: 2.5,
            stuck_countdown: 40,
        })));

        // structures: outer box, then pieces with boxes and start flags.
        let mut w = Writer::new();
        w.varint(SUB_STRUCTURES); w.bool(true);
        w.varint(1);
        write_block_pos(&mut w, [0, 0, 0]); write_block_pos(&mut w, [10, 10, 10]);
        w.varint(1);
        write_block_pos(&mut w, [1, 1, 1]); write_block_pos(&mut w, [2, 2, 2]);
        w.bool(true);
        let bytes = w.into_vec();
        assert_eq!(decode_update(&mut Reader::new(&bytes)).unwrap().value, Some(DebugValue::Structures(vec![DebugStructureInfo {
            bounding_box: DebugBox { min: [0, 0, 0], max: [10, 10, 10] },
            pieces: vec![DebugStructurePiece {
                bounding_box: DebugBox { min: [1, 1, 1], max: [2, 2, 2] },
                is_start: true,
            }],
        }])));

        // game_events event: registry id + Vec3.
        let mut w = Writer::new();
        w.varint(SUB_GAME_EVENTS); w.varint(3); w.f64(1.5); w.f64(-2.25); w.f64(3.0);
        let bytes = w.into_vec();
        let event = decode_event(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(event, DebugEvent {
            subscription: SUB_GAME_EVENTS,
            value: DebugValue::GameEvent(DebugGameEventInfo { event: 3, pos: [1.5, -2.25, 3.0] }),
        });
    }

    #[test]
    fn debug_packet_wrappers_decode_positions() {
        let mut w = Writer::new();
        write_block_pos(&mut w, [1, 64, -3]);
        w.varint(SUB_NEIGHBOR_UPDATES); w.bool(true); write_block_pos(&mut w, [1, 63, -3]);
        let bytes = w.into_vec();
        let block = decode_block_value(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(block.pos, [1, 64, -3]);
        assert_eq!(block.update.value, Some(DebugValue::NeighborUpdate([1, 63, -3])));

        let mut w = Writer::new();
        w.i64((5i64) | ((-7i64) << 32));
        w.varint(SUB_POIS); w.bool(false);
        let bytes = w.into_vec();
        let chunk = decode_chunk_value(&mut Reader::new(&bytes)).unwrap();
        assert_eq!((chunk.chunk_x, chunk.chunk_z), (5, -7));
        assert_eq!(chunk.update.value, None);

        let mut w = Writer::new();
        w.varint(42);
        w.varint(SUB_ENTITY_BLOCK_INTERSECTIONS); w.bool(true); w.varint(2);
        let bytes = w.into_vec();
        let entity = decode_entity_value(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(entity.entity_id, 42);
        assert_eq!(entity.update.value, Some(DebugValue::BlockIntersection(2)));
    }
}
