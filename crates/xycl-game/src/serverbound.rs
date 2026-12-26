//! Encoders for less common serverbound play packets (26.4 wire format).
//!
//! These are kept separate from the client so the exact byte layouts can be
//! unit-tested without a socket.

use crate::error::{Error, Result};
use crate::io::Writer;

/// Minecraft's packed BlockPos: x in bits 38.., z in bits 12..37, y in bits 0..11 (signed).
fn block_pos_long(pos: [i32; 3]) -> i64 {
    ((((pos[0] as i64) & 0x3FF_FFFF) << 38)
        | (((pos[2] as i64) & 0x3FF_FFFF) << 12)
        | ((pos[1] as i64) & 0xFFF))
}

/// ServerboundSelectBundleItemPacket: slotId VarInt, selectedItemIndex VarInt.
pub fn encode_select_bundle_item(slot_id: i32, selected_item_index: i32) -> Result<Vec<u8>> {
    if slot_id < 0 || selected_item_index < 0 {
        return Err(Error::Protocol("bundle selection indices must be non-negative".into()));
    }
    let mut w = Writer::new();
    w.varint(slot_id);
    w.varint(selected_item_index);
    Ok(w.into_vec())
}

/// Difficulty enum ids as written by EnumStreamCodec: 0 peaceful, 1 easy, 2 normal, 3 hard.
pub fn encode_change_difficulty(difficulty: i32) -> Result<Vec<u8>> {
    if !(0..=3).contains(&difficulty) {
        return Err(Error::Protocol(format!("difficulty out of range: {difficulty}")));
    }
    let mut w = Writer::new();
    w.varint(difficulty);
    Ok(w.into_vec())
}

/// GameType enum ids: 0 survival, 1 creative, 2 adventure, 3 spectator.
pub fn encode_change_game_mode(mode: i32) -> Result<Vec<u8>> {
    if !(0..=3).contains(&mode) {
        return Err(Error::Protocol(format!("game mode out of range: {mode}")));
    }
    let mut w = Writer::new();
    w.varint(mode);
    Ok(w.into_vec())
}

/// ServerboundChatAckPacket: last-seen message offset VarInt.
pub fn encode_chat_ack(offset: i32) -> Result<Vec<u8>> {
    if offset < 0 {
        return Err(Error::Protocol(format!("chat ack offset out of range: {offset}")));
    }
    let mut w = Writer::new();
    w.varint(offset);
    Ok(w.into_vec())
}

/// ServerboundClientInformationPacket: locale, view distance, chat visibility,
/// colors flag, model customization, main hand, text filtering, server listing, particles.
pub fn encode_client_information(
    locale: &str,
    view_distance: i32,
    chat_visibility: i32,
    chat_colors: bool,
    model: u8,
    main_hand: i32,
    text_filtering: bool,
    server_listing: bool,
    particles: i32,
) -> Result<Vec<u8>> {
    if locale.is_empty() || locale.len() > 16 {
        return Err(Error::Protocol("client locale must be 1..=16 bytes".into()));
    }
    if !(0..=32).contains(&view_distance) {
        return Err(Error::Protocol(format!("view distance out of range: {view_distance}")));
    }
    if !(0..=2).contains(&chat_visibility) {
        return Err(Error::Protocol(format!("chat visibility out of range: {chat_visibility}")));
    }
    if model > 2 || !(0..=2).contains(&main_hand) || !(0..=2).contains(&particles) {
        return Err(Error::Protocol("client information enum out of range".into()));
    }
    let mut w = Writer::new();
    w.utf(locale);
    w.u8(view_distance as u8);
    w.varint(chat_visibility);
    w.bool(chat_colors);
    w.u8(model);
    w.varint(main_hand);
    w.bool(text_filtering);
    w.bool(server_listing);
    w.varint(particles);
    Ok(w.into_vec())
}

/// ServerboundCustomPayloadPacket: channel identifier followed by raw payload bytes.
pub fn encode_custom_payload(channel: &str, payload: &[u8]) -> Result<Vec<u8>> {
    if channel.is_empty() {
        return Err(Error::Protocol("custom payload channel is empty".into()));
    }
    if payload.len() > 32767 {
        return Err(Error::Protocol(format!("custom payload too large: {} bytes", payload.len())));
    }
    let mut w = Writer::new();
    w.utf(channel);
    w.bytes(payload);
    Ok(w.into_vec())
}

/// ServerboundDebugSubscriptionRequestPacket: set of debug subscription registry ids.
pub fn encode_debug_subscription_request(ids: &[i32]) -> Result<Vec<u8>> {
    if ids.len() > 32 {
        return Err(Error::Protocol("too many debug subscriptions".into()));
    }
    if ids.iter().any(|id| *id < 0) {
        return Err(Error::Protocol("debug subscription id out of range".into()));
    }
    let mut w = Writer::new();
    w.varint(ids.len() as i32);
    for id in ids { w.varint(*id); }
    Ok(w.into_vec())
}

/// ServerboundEditBookPacket: slot VarInt, up to 100 pages of 1024 chars,
/// optional title (max 32 chars).
pub fn encode_edit_book(slot: i32, pages: &[String], title: Option<&str>) -> Result<Vec<u8>> {
    if slot < 0 {
        return Err(Error::Protocol(format!("book slot out of range: {slot}")));
    }
    if pages.len() > 100 {
        return Err(Error::Protocol("book has more than 100 pages".into()));
    }
    for page in pages {
        if page.chars().count() > 1024 {
            return Err(Error::Protocol("book page is longer than 1024 characters".into()));
        }
    }
    if let Some(title) = title {
        if title.chars().count() > 32 {
            return Err(Error::Protocol("book title is longer than 32 characters".into()));
        }
    }
    let mut w = Writer::new();
    w.varint(slot);
    w.varint(pages.len() as i32);
    for page in pages { w.utf(page); }
    match title {
        Some(title) => { w.bool(true); w.utf(title); }
        None => w.bool(false),
    }
    Ok(w.into_vec())
}

/// ServerboundBlockEntityTagQueryPacket: transaction id VarInt then packed BlockPos.
pub fn encode_block_entity_tag_query(transaction_id: i32, pos: [i32; 3]) -> Result<Vec<u8>> {
    if transaction_id < 0 {
        return Err(Error::Protocol("tag query transaction id out of range".into()));
    }
    let mut w = Writer::new();
    w.varint(transaction_id);
    w.i64(block_pos_long(pos));
    Ok(w.into_vec())
}

/// ServerboundEntityTagQueryPacket: transaction id VarInt then entity id VarInt.
pub fn encode_entity_tag_query(transaction_id: i32, entity_id: i32) -> Result<Vec<u8>> {
    if transaction_id < 0 || entity_id < 0 {
        return Err(Error::Protocol("tag query ids must be non-negative".into()));
    }
    let mut w = Writer::new();
    w.varint(transaction_id);
    w.varint(entity_id);
    Ok(w.into_vec())
}

/// ServerboundJigsawGeneratePacket: packed BlockPos, levels VarInt, keepJigsaws bool.
pub fn encode_jigsaw_generate(pos: [i32; 3], levels: i32, keep_jigsaws: bool) -> Result<Vec<u8>> {
    if levels < 0 {
        return Err(Error::Protocol("jigsaw levels must be non-negative".into()));
    }
    let mut w = Writer::new();
    w.i64(block_pos_long(pos));
    w.varint(levels);
    w.bool(keep_jigsaws);
    Ok(w.into_vec())
}

/// ServerboundLockDifficultyPacket: locked bool.
pub fn encode_lock_difficulty(locked: bool) -> Vec<u8> {
    let mut w = Writer::new();
    w.bool(locked);
    w.into_vec()
}

/// ServerboundMoveVehiclePacket: Vec3 position, float yRot, float xRot, onGround bool.
pub fn encode_move_vehicle(
    x: f64, y: f64, z: f64, y_rot: f32, x_rot: f32, on_ground: bool,
) -> Vec<u8> {
    let mut w = Writer::new();
    w.f64(x);
    w.f64(y);
    w.f64(z);
    w.f32(y_rot);
    w.f32(x_rot);
    w.bool(on_ground);
    w.into_vec()
}

/// ServerboundPaddleBoatPacket: left and right paddle bools.
pub fn encode_paddle_boat(left: bool, right: bool) -> Vec<u8> {
    let mut w = Writer::new();
    w.bool(left);
    w.bool(right);
    w.into_vec()
}

/// ServerboundPlayerAbilitiesPacket: one bitfield byte, bit 1 = flying.
pub fn encode_player_abilities(flying: bool) -> Vec<u8> {
    let mut w = Writer::new();
    w.u8(if flying { 2 } else { 0 });
    w.into_vec()
}

/// ServerboundSetCreativeModeSlotPacket: short slot, optional ItemStack
/// (count 0 for empty; otherwise count, item id, empty positive/negative patches).
pub fn encode_set_creative_mode_slot(slot: i16, item_id: i32, count: i32) -> Result<Vec<u8>> {
    if count < 0 || count > 64 {
        return Err(Error::Protocol(format!("creative stack count out of range: {count}")));
    }
    let mut w = Writer::new();
    w.u16(slot as u16);
    if count == 0 {
        w.varint(0);
    } else {
        if item_id <= 0 {
            return Err(Error::Protocol(format!("creative item id out of range: {item_id}")));
        }
        w.varint(count);
        w.varint(item_id);
        w.varint(0);
        w.varint(0);
    }
    Ok(w.into_vec())
}

/// ServerboundSetGameRulePacket: list of (rule identifier, value string).
pub fn encode_set_game_rule(entries: &[(String, String)]) -> Result<Vec<u8>> {
    if entries.is_empty() {
        return Err(Error::Protocol("game rule list is empty".into()));
    }
    let mut w = Writer::new();
    w.varint(entries.len() as i32);
    for (key, value) in entries {
        if key.is_empty() || key.len() > 32767 {
            return Err(Error::Protocol("game rule key has invalid length".into()));
        }
        if value.len() > 32767 {
            return Err(Error::Protocol("game rule value is too long".into()));
        }
        w.utf(key);
        w.utf(value);
    }
    Ok(w.into_vec())
}

/// ServerboundSpectatorActionPacket: OptionalInt (VarInt 0 = stop spectating,
/// otherwise spectate entity id + 1).
pub fn encode_spectator_action(entity_id: Option<i32>) -> Result<Vec<u8>> {
    let mut w = Writer::new();
    match entity_id {
        Some(id) if id >= 0 => w.varint(id.checked_add(1).ok_or_else(|| Error::Protocol("spectator entity id overflow".into()))?),
        Some(id) => return Err(Error::Protocol(format!("spectator entity id out of range: {id}"))),
        None => w.varint(0),
    }
    Ok(w.into_vec())
}

/// ServerboundTeleportToEntityPacket: target UUID (16 raw bytes).
pub fn encode_teleport_to_entity(uuid: [u8; 16]) -> Vec<u8> {
    let mut w = Writer::new();
    w.uuid(&uuid);
    w.into_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_encoders_match_26_4_layouts() {
        assert_eq!(encode_select_bundle_item(3, 2).unwrap(), vec![3, 2]);
        assert_eq!(encode_change_difficulty(2).unwrap(), vec![2]);
        assert_eq!(encode_change_game_mode(1).unwrap(), vec![1]);
        assert_eq!(encode_chat_ack(5).unwrap(), vec![5]);
        assert_eq!(encode_change_difficulty(4).unwrap_err().to_string().contains("difficulty"), true);
        assert_eq!(encode_player_abilities(true), vec![2]);
        assert_eq!(encode_player_abilities(false), vec![0]);
        assert_eq!(encode_lock_difficulty(true), vec![1]);
        assert_eq!(encode_paddle_boat(true, false), vec![1, 0]);
        assert_eq!(encode_spectator_action(None).unwrap(), vec![0]);
        assert_eq!(encode_spectator_action(Some(4)).unwrap(), vec![5]);
        assert_eq!(encode_teleport_to_entity([7u8; 16]), vec![7u8; 16]);
        assert_eq!(encode_move_vehicle(1.0, 2.0, 3.0, 90.0, -45.0, true)[..8], 1.0f64.to_be_bytes());
    }

    #[test]
    fn variable_length_encoders_round_trip_through_reader() {
        use crate::io::Reader;
        let pages = vec!["page one".to_string(), "page two".to_string()];
        let book = encode_edit_book(4, &pages, Some("Title")).unwrap();
        let mut r = Reader::new(&book);
        assert_eq!(r.read_varint().unwrap(), 4);
        assert_eq!(r.read_varint().unwrap(), 2);
        assert_eq!(r.read_utf(1024).unwrap(), "page one");
        assert_eq!(r.read_utf(1024).unwrap(), "page two");
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_utf(32).unwrap(), "Title");
        assert_eq!(r.remaining(), 0);

        let rules = encode_set_game_rule(&[("minecraft:do_daylight_cycle".into(), "false".into())]).unwrap();
        let mut r = Reader::new(&rules);
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_utf(32767).unwrap(), "minecraft:do_daylight_cycle");
        assert_eq!(r.read_utf(32767).unwrap(), "false");

        let payload = encode_custom_payload("xycl:test", &[1, 2, 3]).unwrap();
        let mut r = Reader::new(&payload);
        assert_eq!(r.read_utf(32767).unwrap(), "xycl:test");
        assert_eq!(r.read_bytes(3).unwrap(), &[1, 2, 3]);

        let slot = encode_set_creative_mode_slot(36, 1, 2).unwrap();
        assert_eq!(slot[..2], 36u16.to_be_bytes());
        let empty = encode_set_creative_mode_slot(36, 0, 0).unwrap();
        assert_eq!(empty, vec![0, 36, 0]);

        let info = encode_client_information("en_us", 2, 0, true, 0, 1, false, false, 0).unwrap();
        let mut r = Reader::new(&info);
        assert_eq!(r.read_utf(16).unwrap(), "en_us");
        assert_eq!(r.read_u8().unwrap(), 2);
        assert_eq!(r.read_varint().unwrap(), 0);
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_u8().unwrap(), 0);
        assert_eq!(r.read_varint().unwrap(), 1);
        assert!(!r.read_bool().unwrap());
        assert!(!r.read_bool().unwrap());
        assert_eq!(r.read_varint().unwrap(), 0);

        let subs = encode_debug_subscription_request(&[1, 3]).unwrap();
        assert_eq!(subs, vec![2, 1, 3]);
    }
}