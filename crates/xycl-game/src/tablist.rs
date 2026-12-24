//! Player list (tab list) state from clientbound player info packets.
use crate::error::Result;
use crate::io::Reader;
use crate::nbt::read_component;
use std::collections::HashMap;

/// Action bits of ClientboundPlayerInfoUpdatePacket in enum order.
const ACTION_ADD_PLAYER: i32 = 1 << 0;
const ACTION_INITIALIZE_CHAT: i32 = 1 << 1;
const ACTION_UPDATE_GAME_MODE: i32 = 1 << 2;
const ACTION_UPDATE_LISTED: i32 = 1 << 3;
const ACTION_UPDATE_LATENCY: i32 = 1 << 4;
const ACTION_UPDATE_DISPLAY_NAME: i32 = 1 << 5;
const ACTION_UPDATE_LIST_ORDER: i32 = 1 << 6;
const ACTION_UPDATE_HAT: i32 = 1 << 7;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlayerListEntry {
    pub name: String,
    pub display_name: Option<String>,
    pub game_mode: i32,
    pub listed: bool,
    pub latency: i32,
    pub list_order: i32,
    pub show_hat: bool,
    /// Base64 "textures" property value from the ADD_PLAYER update (skin URL JSON).
    pub skin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TabList {
    pub players: HashMap<[u8; 16], PlayerListEntry>,
    pub header: String,
    pub footer: String,
}

impl TabList {
    /// ClientboundPlayerInfoUpdatePacket: action set as a fixed bitset
    /// (8 actions -> exactly one byte, NOT a VarInt), then one UUID per entry
    /// followed by the fields selected by the actions in enum order.
    pub fn handle_update(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let actions = r.read_u8()? as i32;
        let count = r.read_varint()?.clamp(0, 4096);
        for _ in 0..count {
            let id = r.read_uuid()?;
            let entry = self.players.entry(id).or_default();
            if actions & ACTION_ADD_PLAYER != 0 {
                entry.name = r.read_utf(16)?;
                let properties = r.read_varint()?.clamp(0, 256);
                for _ in 0..properties {
                    let name = r.read_utf(64)?;
                    let value = r.read_utf(32767)?;
                    if r.read_bool()? { let _signature = r.read_utf(4096)?; }
                    if name == "textures" { entry.skin = Some(value); }
                }
            }
            if actions & ACTION_INITIALIZE_CHAT != 0 {
                if r.read_bool()? {
                    let _session = r.read_uuid()?;
                    let _expires_at = r.read_i64()?;
                    let _key = r.read_byte_array(1024)?;
                    let _signature = r.read_byte_array(4096)?;
                }
            }
            if actions & ACTION_UPDATE_GAME_MODE != 0 { entry.game_mode = r.read_varint()?; }
            if actions & ACTION_UPDATE_LISTED != 0 { entry.listed = r.read_bool()?; }
            if actions & ACTION_UPDATE_LATENCY != 0 { entry.latency = r.read_varint()?; }
            if actions & ACTION_UPDATE_DISPLAY_NAME != 0 {
                entry.display_name = if r.read_bool()? { Some(read_component(r)?) } else { None };
            }
            if actions & ACTION_UPDATE_LIST_ORDER != 0 { entry.list_order = r.read_varint()?; }
            if actions & ACTION_UPDATE_HAT != 0 { entry.show_hat = r.read_bool()?; }
        }
        Ok(())
    }

    pub fn handle_remove(&mut self, r: &mut Reader<'_>) -> Result<()> {
        let count = r.read_varint()?.clamp(0, 4096);
        for _ in 0..count {
            let id = r.read_uuid()?;
            self.players.remove(&id);
        }
        Ok(())
    }

    pub fn handle_tab_list(&mut self, r: &mut Reader<'_>) -> Result<()> {
        self.header = read_component(r)?;
        self.footer = read_component(r)?;
        Ok(())
    }

    /// Listed players sorted by list order (ascending), then name.
    pub fn listed(&self) -> Vec<PlayerListEntry> {
        let mut out: Vec<PlayerListEntry> = self.players.values().filter(|p| p.listed && !p.name.is_empty()).cloned().collect();
        out.sort_by(|a, b| a.list_order.cmp(&b.list_order).then_with(|| a.name.cmp(&b.name)));
        out
    }

    pub fn display_name_of(&self, name: &str) -> Option<String> {
        self.players.values().find(|p| p.name == name).and_then(|p| p.display_name.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn uuid(seed: u8) -> [u8; 16] { [seed; 16] }

    fn nbt_text(w: &mut Writer, text: &str) {
        w.u8(10);
        w.u8(8); w.u16(4); w.bytes(b"text"); w.u16(text.len() as u16); w.bytes(text.as_bytes());
        w.u8(0);
    }

    #[test]
    fn add_players_with_properties_and_chat_session() {
        let mut w = Writer::new();
        let actions = ACTION_ADD_PLAYER | ACTION_INITIALIZE_CHAT | ACTION_UPDATE_LISTED | ACTION_UPDATE_LATENCY;
        w.varint(actions);
        w.varint(2);
        for (i, name) in ["Alex", "Steve"].into_iter().enumerate() {
            w.uuid(&uuid(i as u8 + 1));
            w.utf(name);
            w.varint(1);
            w.utf("textures"); w.utf("abc"); w.bool(true); w.utf("sig");
            w.bool(true);
            w.uuid(&uuid(9));
            w.i64(1_700_000_000_000);
            w.varint(3); w.bytes(&[1, 2, 3]);
            w.varint(4); w.bytes(&[4, 5, 6, 7]);
            w.bool(true);
            w.varint(40 + i as i32);
        }
        let bytes = w.into_vec();
        let mut tab = TabList::default();
        tab.handle_update(&mut Reader::new(&bytes)).unwrap();
        let listed = tab.listed();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "Alex");
        assert_eq!(listed[1].latency, 41);
        assert_eq!(tab.players[&uuid(1)].list_order, 0);
        assert_eq!(tab.players[&uuid(1)].skin.as_deref(), Some("abc"));

        // Display name update and list order re-sort.
        let mut w = Writer::new();
        w.varint(ACTION_UPDATE_DISPLAY_NAME | ACTION_UPDATE_LIST_ORDER);
        w.varint(1);
        w.uuid(&uuid(2));
        w.bool(true); nbt_text(&mut w, "Steve123");
        w.varint(-5);
        let bytes = w.into_vec();
        tab.handle_update(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(tab.listed()[0].display_name.as_deref(), Some("Steve123"));

        // Remove one player.
        let mut w = Writer::new();
        w.varint(1); w.uuid(&uuid(1));
        let bytes = w.into_vec();
        tab.handle_remove(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(tab.listed().len(), 1);
    }

    #[test]
    fn tab_header_and_footer_components() {
        let mut w = Writer::new();
        nbt_text(&mut w, "Header");
        nbt_text(&mut w, "Footer");
        let bytes = w.into_vec();
        let mut tab = TabList::default();
        tab.handle_tab_list(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(tab.header, "Header");
        assert_eq!(tab.footer, "Footer");
    }

    #[test]
    fn action_set_is_a_fixed_bitset_not_a_varint() {
        // 0xFF sets every action bit in one fixed byte; a VarInt reader would
        // treat it as a continuation and then run out of bytes.
        let mut w = Writer::new();
        w.u8(0xff);
        w.varint(0);
        let bytes = w.into_vec();
        let mut tab = TabList::default();
        tab.handle_update(&mut Reader::new(&bytes)).unwrap();
        assert!(tab.players.is_empty());
    }
}
