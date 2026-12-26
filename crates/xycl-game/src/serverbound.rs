//! Encoders for less common serverbound play packets (26.4 wire format).
//!
//! These are kept separate from the client so the exact byte layouts can be
//! unit-tested without a socket.

use crate::error::{Error, Result};
use crate::io::Writer;
use crate::nbt::{write_nbt, Nbt};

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

/// ServerboundPlayerActionPacket: action VarInt, packed BlockPos, face byte, sequence VarInt.
pub fn encode_player_action(action: u8, pos: [i32; 3], face: u8, seq: i32) -> Vec<u8> {
    let mut w = Writer::new();
    w.varint(action as i32);
    w.i64(block_pos_long(pos));
    w.u8(face);
    w.varint(seq);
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

fn move_flags(on_ground: bool, horizontal_collision: bool) -> u8 {
    (if on_ground { 1 } else { 0 }) | (if horizontal_collision { 2 } else { 0 })
}

/// ServerboundMovePlayerPacket.Pos (id 30): x, y, z doubles then the flags byte.
pub fn encode_move_player_pos(
    x: f64, y: f64, z: f64, on_ground: bool, horizontal_collision: bool,
) -> Vec<u8> {
    let mut w = Writer::new();
    w.f64(x); w.f64(y); w.f64(z);
    w.u8(move_flags(on_ground, horizontal_collision));
    w.into_vec()
}

/// ServerboundMovePlayerPacket.Rot (id 32): yRot, xRot floats then the flags byte.
pub fn encode_move_player_rot(
    y_rot: f32, x_rot: f32, on_ground: bool, horizontal_collision: bool,
) -> Vec<u8> {
    let mut w = Writer::new();
    w.f32(y_rot); w.f32(x_rot);
    w.u8(move_flags(on_ground, horizontal_collision));
    w.into_vec()
}

/// ServerboundMovePlayerPacket.StatusOnly (id 33): a single flags byte.
pub fn encode_move_player_status(on_ground: bool, horizontal_collision: bool) -> Vec<u8> {
    vec![move_flags(on_ground, horizontal_collision)]
}

/// ServerboundPingRequestPacket: request time as a big-endian long.
pub fn encode_ping_request(time: i64) -> Vec<u8> {
    let mut w = Writer::new();
    w.i64(time);
    w.into_vec()
}

/// ServerboundChatSessionUpdatePacket: RemoteChatSession.Data
/// (UUID session id, Instant expiry millis, X.509 RSA key, key signature).
pub fn encode_chat_session_update(
    session_uuid: [u8; 16], expires_at_millis: i64,
    public_key_x509: &[u8], key_signature: &[u8],
) -> Result<Vec<u8>> {
    if public_key_x509.is_empty() || public_key_x509.len() > 512 {
        return Err(Error::Protocol(format!("chat public key size out of range: {}", public_key_x509.len())));
    }
    if key_signature.len() > 4096 {
        return Err(Error::Protocol(format!("chat key signature too large: {}", key_signature.len())));
    }
    let mut w = Writer::new();
    w.uuid(&session_uuid);
    w.i64(expires_at_millis);
    w.varint(public_key_x509.len() as i32);
    w.bytes(public_key_x509);
    w.varint(key_signature.len() as i32);
    w.bytes(key_signature);
    Ok(w.into_vec())
}

/// ServerboundChatCommandSignedPacket: command, timestamp millis, salt,
/// up to 8 argument signatures (name + 256-byte signature), then
/// LastSeenMessages.Update (offset, 20-bit acknowledged bitset, checksum).
pub fn encode_chat_command_signed(
    command: &str, timestamp_millis: i64, salt: i64,
    argument_signatures: &[(String, [u8; 256])],
    last_seen_offset: i32, acknowledged: [u8; 3], checksum: u8,
) -> Result<Vec<u8>> {
    if last_seen_offset < 0 {
        return Err(Error::Protocol(format!("chat acknowledgement offset out of range: {last_seen_offset}")));
    }
    if argument_signatures.len() > 8 {
        return Err(Error::Protocol("more than 8 chat argument signatures".into()));
    }
    if argument_signatures.iter().any(|(name, _)| name.chars().count() > 16) {
        return Err(Error::Protocol("chat argument name is longer than 16 characters".into()));
    }
    let mut w = Writer::new();
    w.utf(command);
    w.i64(timestamp_millis);
    w.i64(salt);
    w.varint(argument_signatures.len() as i32);
    for (name, signature) in argument_signatures {
        w.utf(name);
        w.bytes(signature);
    }
    w.varint(last_seen_offset);
    w.bytes(&acknowledged);
    w.u8(checksum);
    Ok(w.into_vec())
}

/// CommandBlockEntity.Mode ordinals: 0 sequence, 1 auto, 2 redstone.
/// ServerboundSetCommandBlockPacket: packed pos, command, mode, flag byte
/// (bit 1 track output, bit 2 conditional, bit 3 automatic).
pub fn encode_set_command_block(
    pos: [i32; 3], command: &str, mode: i32,
    track_output: bool, conditional: bool, automatic: bool,
) -> Result<Vec<u8>> {
    if !(0..=2).contains(&mode) {
        return Err(Error::Protocol(format!("command block mode out of range: {mode}")));
    }
    let mut w = Writer::new();
    w.i64(block_pos_long(pos));
    w.utf(command);
    w.varint(mode);
    let mut flags = 0u8;
    if track_output { flags |= 1; }
    if conditional { flags |= 2; }
    if automatic { flags |= 4; }
    w.u8(flags);
    Ok(w.into_vec())
}

/// ServerboundSetCommandMinecartPacket: entity id VarInt, command, track output bool.
pub fn encode_set_command_minecart(entity_id: i32, command: &str, track_output: bool) -> Result<Vec<u8>> {
    if entity_id < 0 {
        return Err(Error::Protocol(format!("command minecart entity id out of range: {entity_id}")));
    }
    let mut w = Writer::new();
    w.varint(entity_id);
    w.utf(command);
    w.bool(track_output);
    Ok(w.into_vec())
}

/// ServerboundSetJigsawBlockPacket: packed pos, name, target, pool identifiers,
/// final state, joint name string, selection priority, placement priority.
pub fn encode_set_jigsaw_block(
    pos: [i32; 3], name: &str, target: &str, pool: &str, final_state: &str,
    joint: &str, selection_priority: i32, placement_priority: i32,
) -> Result<Vec<u8>> {
    if joint != "aligned" && joint != "rollable" {
        return Err(Error::Protocol(format!("jigsaw joint name must be aligned or rollable: {joint}")));
    }
    let mut w = Writer::new();
    w.i64(block_pos_long(pos));
    w.utf(name);
    w.utf(target);
    w.utf(pool);
    w.utf(final_state);
    w.utf(joint);
    w.varint(selection_priority);
    w.varint(placement_priority);
    Ok(w.into_vec())
}

/// Fields of a ServerboundSetStructureBlockPacket. Enum fields use their
/// ordinal ids: `update_type` 0..=3, `mode` 0..=3 (save/load/corner/data),
/// `mirror` 0..=2 (none/left_right/front_back), `rotation` 0..=3.
#[derive(Clone, Copy, Debug)]
pub struct StructureBlockUpdate<'a> {
    pub pos: [i32; 3],
    pub update_type: i32,
    pub mode: i32,
    pub name: &'a str,
    pub offset: [i32; 3],
    pub size: [i32; 3],
    pub mirror: i32,
    pub rotation: i32,
    pub data: &'a str,
    pub ignore_entities: bool,
    pub strict: bool,
    pub show_air: bool,
    pub show_bounding_box: bool,
    pub integrity: f32,
    pub seed: i64,
}

/// ServerboundSetStructureBlockPacket: packed pos, update type, mode, name,
/// three signed offset bytes, three size bytes, mirror, rotation, data,
/// integrity, seed VarLong, flags byte (bit 1 ignore entities, bit 2 show air,
/// bit 3 bounding box, bit 4 strict).
pub fn encode_set_structure_block(update: &StructureBlockUpdate<'_>) -> Result<Vec<u8>> {
    if !(0..=3).contains(&update.update_type) {
        return Err(Error::Protocol(format!("structure update type out of range: {}", update.update_type)));
    }
    if !(0..=3).contains(&update.mode) {
        return Err(Error::Protocol(format!("structure mode out of range: {}", update.mode)));
    }
    if update.offset.iter().any(|v| !(-48..=48).contains(v)) {
        return Err(Error::Protocol(format!("structure offset out of range: {:?}", update.offset)));
    }
    if update.size.iter().any(|v| !(0..=48).contains(v)) {
        return Err(Error::Protocol(format!("structure size out of range: {:?}", update.size)));
    }
    if !(0..=2).contains(&update.mirror) || !(0..=3).contains(&update.rotation) {
        return Err(Error::Protocol("structure mirror or rotation out of range".into()));
    }
    if update.data.chars().count() > 128 {
        return Err(Error::Protocol("structure metadata is longer than 128 characters".into()));
    }
    if !update.integrity.is_finite() || !(0.0..=1.0).contains(&update.integrity) {
        return Err(Error::Protocol(format!("structure integrity out of range: {}", update.integrity)));
    }
    let mut w = Writer::new();
    w.i64(block_pos_long(update.pos));
    w.varint(update.update_type);
    w.varint(update.mode);
    w.utf(update.name);
    for v in update.offset { w.u8((v as i8) as u8); }
    for v in update.size { w.u8(v as u8); }
    w.varint(update.mirror);
    w.varint(update.rotation);
    w.utf(update.data);
    w.f32(update.integrity);
    w.varlong(update.seed);
    let mut flags = 0u8;
    if update.ignore_entities { flags |= 1; }
    if update.show_air { flags |= 2; }
    if update.show_bounding_box { flags |= 4; }
    if update.strict { flags |= 8; }
    w.u8(flags);
    Ok(w.into_vec())
}

/// TestBlockMode ids: 0 start, 1 log, 2 fail, 3 accept.
/// ServerboundSetTestBlockPacket: packed pos, mode, message UTF.
pub fn encode_set_test_block(pos: [i32; 3], mode: i32, message: &str) -> Result<Vec<u8>> {
    if !(0..=3).contains(&mode) {
        return Err(Error::Protocol(format!("test block mode out of range: {mode}")));
    }
    let mut w = Writer::new();
    w.i64(block_pos_long(pos));
    w.varint(mode);
    w.utf(message);
    Ok(w.into_vec())
}

/// ServerboundTestInstanceBlockActionPacket: packed pos, action enum id
/// (0 init, 1 query, 2 set, 3 reset, 4 save, 5 export, 6 run), then
/// TestInstanceBlockEntity.Data: optional test key, size Vec3i, rotation,
/// ignore entities, status (0 cleared, 1 running, 2 finished), optional
/// error component.
pub fn encode_test_instance_block_action(
    pos: [i32; 3], action: i32, test: Option<&str>, size: [i32; 3],
    rotation: i32, ignore_entities: bool, status: i32, error_message: Option<&str>,
) -> Result<Vec<u8>> {
    if !(0..=6).contains(&action) {
        return Err(Error::Protocol(format!("test instance action out of range: {action}")));
    }
    if !(0..=3).contains(&rotation) || !(0..=2).contains(&status) {
        return Err(Error::Protocol("test instance rotation or status out of range".into()));
    }
    let mut w = Writer::new();
    w.i64(block_pos_long(pos));
    w.varint(action);
    match test {
        Some(key) => { w.bool(true); w.utf(key); }
        None => w.bool(false),
    }
    for v in size { w.varint(v); }
    w.varint(rotation);
    w.bool(ignore_entities);
    w.varint(status);
    match error_message {
        Some(message) => {
            w.bool(true);
            write_nbt(&mut w, &Nbt::String(message.to_string()))?;
        }
        None => w.bool(false),
    }
    Ok(w.into_vec())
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
    fn player_action_encoder_uses_26_4_action_ids() {
        use crate::io::Reader;
        for (action, expected) in [(4u8, 4i32), (5u8, 5i32)] {
            let bytes = encode_player_action(action, [1, 2, 3], 0, 0);
            assert_eq!(bytes.len(), 11);
            let mut r = Reader::new(&bytes);
            assert_eq!(r.read_varint().unwrap(), expected);
            assert_eq!(r.read_i64().unwrap(), super::block_pos_long([1, 2, 3]));
            assert_eq!(r.read_u8().unwrap(), 0);
            assert_eq!(r.read_varint().unwrap(), 0);
            assert_eq!(r.remaining(), 0);
        }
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

    #[test]
    fn movement_ping_and_chat_encoders_match_26_4_layouts() {
        use crate::io::Reader;
        let pos = encode_move_player_pos(1.5, -2.0, 3.25, true, false);
        assert_eq!(pos.len(), 25);
        assert_eq!(&pos[..8], &1.5f64.to_be_bytes());
        assert_eq!(&pos[16..24], &3.25f64.to_be_bytes());
        assert_eq!(pos[24], 1);
        assert_eq!(encode_move_player_pos(0.0, 0.0, 0.0, false, true)[24], 2);
        assert_eq!(encode_move_player_pos(0.0, 0.0, 0.0, true, true)[24], 3);

        let rot = encode_move_player_rot(90.0, -45.0, true, true);
        assert_eq!(rot.len(), 9);
        assert_eq!(&rot[..4], &90.0f32.to_be_bytes());
        assert_eq!(&rot[4..8], &(-45.0f32).to_be_bytes());
        assert_eq!(rot[8], 3);
        assert_eq!(encode_move_player_status(false, true), vec![2]);
        assert_eq!(encode_ping_request(0x0102030405060708), 0x0102030405060708i64.to_be_bytes().to_vec());

        let update = encode_chat_session_update([9u8; 16], 123456, &[1, 2, 3], &[4, 5]).unwrap();
        let mut r = Reader::new(&update);
        assert_eq!(r.read_bytes(16).unwrap(), &[9u8; 16]);
        assert_eq!(r.read_i64().unwrap(), 123456);
        assert_eq!(r.read_varint().unwrap(), 3);
        assert_eq!(r.read_bytes(3).unwrap(), &[1, 2, 3]);
        assert_eq!(r.read_varint().unwrap(), 2);
        assert_eq!(r.read_bytes(2).unwrap(), &[4, 5]);
        assert_eq!(r.remaining(), 0);
        assert!(encode_chat_session_update([0; 16], 0, &[], &[]).is_err());
        assert!(encode_chat_session_update([0; 16], 0, &[1], &vec![0; 4097]).is_err());

        let signed = encode_chat_command_signed("say hi", 42, 7, &[("who".into(), [0xabu8; 256])], 3, [1, 2, 3], 9).unwrap();
        let mut r = Reader::new(&signed);
        assert_eq!(r.read_utf(32767).unwrap(), "say hi");
        assert_eq!(r.read_i64().unwrap(), 42);
        assert_eq!(r.read_i64().unwrap(), 7);
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_utf(16).unwrap(), "who");
        assert_eq!(r.read_bytes(256).unwrap(), &[0xabu8; 256]);
        assert_eq!(r.read_varint().unwrap(), 3);
        assert_eq!(r.read_bytes(3).unwrap(), &[1, 2, 3]);
        assert_eq!(r.read_u8().unwrap(), 9);
        assert_eq!(r.remaining(), 0);
        assert!(encode_chat_command_signed("x", 0, 0, &[("12345678901234567".into(), [0; 256])], 0, [0; 3], 0).is_err());
        assert!(encode_chat_command_signed("x", 0, 0, &[], -1, [0; 3], 0).is_err());
    }

    #[test]
    fn block_and_test_encoders_match_26_4_layouts() {
        use crate::io::Reader;
        let pos = [1, 64, -3];
        let command = encode_set_command_block(pos, "say hi", 1, true, false, true).unwrap();
        let mut r = Reader::new(&command);
        assert_eq!(r.read_i64().unwrap(), block_pos_long(pos));
        assert_eq!(r.read_utf(32767).unwrap(), "say hi");
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_u8().unwrap(), 5);
        assert_eq!(r.remaining(), 0);
        assert!(encode_set_command_block(pos, "say hi", 3, false, false, false).is_err());

        let cart = encode_set_command_minecart(12, "say hi", true).unwrap();
        assert_eq!(cart, {
            let mut w = Writer::new();
            w.varint(12); w.utf("say hi"); w.bool(true);
            w.into_vec()
        });
        assert!(encode_set_command_minecart(-1, "x", false).is_err());

        let jigsaw = encode_set_jigsaw_block(pos, "minecraft:bottom", "minecraft:building", "minecraft:woodland_mansion", "minecraft:planks", "rollable", 5, 2).unwrap();
        let mut r = Reader::new(&jigsaw);
        assert_eq!(r.read_i64().unwrap(), block_pos_long(pos));
        assert_eq!(r.read_utf(32767).unwrap(), "minecraft:bottom");
        assert_eq!(r.read_utf(32767).unwrap(), "minecraft:building");
        assert_eq!(r.read_utf(32767).unwrap(), "minecraft:woodland_mansion");
        assert_eq!(r.read_utf(32767).unwrap(), "minecraft:planks");
        assert_eq!(r.read_utf(32767).unwrap(), "rollable");
        assert_eq!(r.read_varint().unwrap(), 5);
        assert_eq!(r.read_varint().unwrap(), 2);
        assert_eq!(r.remaining(), 0);
        assert!(encode_set_jigsaw_block(pos, "a", "b", "c", "d", "sideways", 0, 0).is_err());

        let update = StructureBlockUpdate {
            pos, update_type: 0, mode: 3, name: "xycl:demo", offset: [0, 1, -2], size: [5, 6, 7],
            mirror: 1, rotation: 2, data: "meta", ignore_entities: true, strict: false,
            show_air: true, show_bounding_box: false, integrity: 0.5, seed: 300,
        };
        let structure = encode_set_structure_block(&update).unwrap();
        let mut r = Reader::new(&structure);
        assert_eq!(r.read_i64().unwrap(), block_pos_long(pos));
        assert_eq!(r.read_varint().unwrap(), 0);
        assert_eq!(r.read_varint().unwrap(), 3);
        assert_eq!(r.read_utf(32767).unwrap(), "xycl:demo");
        assert_eq!(r.read_bytes(3).unwrap(), &[0, 1, 0xfe]);
        assert_eq!(r.read_bytes(3).unwrap(), &[5, 6, 7]);
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_varint().unwrap(), 2);
        assert_eq!(r.read_utf(32767).unwrap(), "meta");
        assert_eq!(r.read_bytes(4).unwrap(), &0.5f32.to_be_bytes());
        let mut seed = 0i64;
        let mut shift = 0;
        loop {
            let byte = r.read_u8().unwrap();
            seed |= ((byte & 0x7f) as i64) << shift;
            if byte & 0x80 == 0 { break; }
            shift += 7;
        }
        assert_eq!(seed, 300);
        assert_eq!(r.read_u8().unwrap(), 3);
        assert_eq!(r.remaining(), 0);
        let mut bad = update; bad.offset = [49, 0, 0];
        assert!(encode_set_structure_block(&bad).is_err());
        let mut bad = update; bad.size = [49, 0, 0];
        assert!(encode_set_structure_block(&bad).is_err());
        let mut bad = update; bad.integrity = 1.5;
        assert!(encode_set_structure_block(&bad).is_err());

        let test_block = encode_set_test_block(pos, 2, "boom").unwrap();
        let mut r = Reader::new(&test_block);
        assert_eq!(r.read_i64().unwrap(), block_pos_long(pos));
        assert_eq!(r.read_varint().unwrap(), 2);
        assert_eq!(r.read_utf(32767).unwrap(), "boom");
        assert_eq!(r.remaining(), 0);
        assert!(encode_set_test_block(pos, 4, "x").is_err());

        let action = encode_test_instance_block_action(pos, 2, Some("minecraft:default"), [3, 4, 5], 1, true, 0, None).unwrap();
        let mut r = Reader::new(&action);
        assert_eq!(r.read_i64().unwrap(), block_pos_long(pos));
        assert_eq!(r.read_varint().unwrap(), 2);
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_utf(32767).unwrap(), "minecraft:default");
        assert_eq!((r.read_varint().unwrap(), r.read_varint().unwrap(), r.read_varint().unwrap()), (3, 4, 5));
        assert_eq!(r.read_varint().unwrap(), 1);
        assert!(r.read_bool().unwrap());
        assert_eq!(r.read_varint().unwrap(), 0);
        assert!(!r.read_bool().unwrap());
        assert_eq!(r.remaining(), 0);
        assert!(encode_test_instance_block_action(pos, 7, None, [1, 1, 1], 0, false, 0, None).is_err());
        assert!(encode_test_instance_block_action(pos, 0, None, [1, 1, 1], 4, false, 0, None).is_err());
    }
}
