use crate::error::{Error, Result};
use crate::io::Reader;
use crate::world::skip_nbt;
use std::collections::HashMap;

/// Registries synchronized by the server during the configuration phase.
/// The order of entries in each list is the numeric registry id used on the wire.
#[derive(Debug, Default, Clone)]
pub struct Registries {
    entries: HashMap<String, Vec<String>>,
}

impl Registries {
    /// Parse a 26.4 ClientboundRegistryDataPacket body (registry identifier, then a
    /// list of (identifier, optional NBT data) entries).
    pub fn read_packet(&mut self, r: &mut Reader<'_>) -> Result<&str> {
        let key = r.read_utf(32767)?;
        let count = r.read_varint()?;
        if count < 0 || count > 500_000 {
            return Err(Error::Protocol(format!("bad registry entry count {count} for {key}")));
        }
        let mut list = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let id = r.read_utf(32767)?;
            if r.read_bool()? {
                skip_nbt(r)?;
            }
            list.push(id);
        }
        self.entries.insert(key.clone(), list);
        Ok(self.entries.get_key_value(&key).map(|(k, _)| k.as_str()).unwrap())
    }

    pub fn len(&self, registry: &str) -> usize {
        self.entries.get(registry).map(|v| v.len()).unwrap_or(0)
    }

    pub fn name_of(&self, registry: &str, id: u32) -> Option<&str> {
        self.entries.get(registry).and_then(|v| v.get(id as usize)).map(|s| s.as_str())
    }

    pub fn id_of(&self, registry: &str, name: &str) -> Option<u32> {
        self.entries.get(registry).and_then(|v| v.iter().position(|s| s == name)).map(|i| i as u32)
    }

    /// Item and entity type registries are static on both sides (not synced during
    /// configuration), so fall back to the built-in tables generated from the 26.4 jar.
    pub fn item_name(&self, id: u32) -> Option<&str> {
        self.name_of("minecraft:item", id).or_else(|| crate::builtin::item_name(id))
    }
    pub fn entity_type_name(&self, id: u32) -> Option<&str> {
        self.name_of("minecraft:entity_type", id).or_else(|| crate::builtin::entity_type_name(id))
    }
    pub fn block_name(&self, id: u32) -> Option<&str> { self.name_of("minecraft:block", id) }
    pub fn registry_names(&self) -> Vec<&str> { self.entries.keys().map(|s| s.as_str()).collect() }
}
