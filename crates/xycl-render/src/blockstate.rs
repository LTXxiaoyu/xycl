//! Global block-state registry mapping (id -> block + property string).
//! The table is generated from Minecraft 26.4's own registry during development.
use flate2::read::GzDecoder;
use std::collections::HashMap;
use std::io::Read;
use std::sync::OnceLock;

const TABLE_GZ: &[u8] = include_bytes!("../data/blockstates.tsv.gz");

#[derive(Debug, Clone)]
pub struct StateEntry {
    pub block: u32,
    pub key: String,
}

pub struct BlockStateTable {
    blocks: Vec<String>,
    states: Vec<StateEntry>,
}

impl BlockStateTable {
    pub fn load() -> &'static Self {
        static TABLE: OnceLock<BlockStateTable> = OnceLock::new();
        TABLE.get_or_init(Self::parse)
    }

    fn parse() -> Self {
        let mut raw = Vec::new();
        GzDecoder::new(TABLE_GZ).read_to_end(&mut raw).expect("decompress blockstate table");
        let text = String::from_utf8_lossy(&raw);
        let mut blocks = Vec::new();
        let mut block_index = HashMap::new();
        let mut states = Vec::new();
        for line in text.lines() {
            let mut parts = line.splitn(3, '\t');
            let Some(id) = parts.next().and_then(|s| s.trim().parse::<u32>().ok()) else { continue };
            let name = parts.next().unwrap_or("minecraft:air").trim();
            let key = parts.next().unwrap_or("").trim().to_string();
            let block = *block_index.entry(name.to_string()).or_insert_with(|| {
                blocks.push(name.to_string());
                (blocks.len() - 1) as u32
            });
            if states.len() <= id as usize {
                states.resize(id as usize + 1, StateEntry { block: 0, key: String::new() });
            }
            states[id as usize] = StateEntry { block, key };
        }
        Self { blocks, states }
    }

    pub fn state(&self, id: u32) -> Option<&StateEntry> {
        self.states.get(id as usize)
    }

    pub fn block_name(&self, id: u32) -> Option<&str> {
        let e = self.state(id)?;
        self.blocks.get(e.block as usize).map(|s| s.as_str())
    }

    /// All block names in registry-id order (first state id order).
    pub fn block_names(&self) -> impl Iterator<Item = &str> {
        self.blocks.iter().map(String::as_str)
    }

    pub fn variant_key(&self, id: u32) -> &str {
        self.state(id).map(|e| e.key.as_str()).unwrap_or("")
    }

    /// First state id of a block matching all required properties (empty props: first state).
    pub fn find_state(&self, block: &str, props: &[(&str, &str)]) -> Option<u32> {
        for (id, entry) in self.states.iter().enumerate() {
            if self.blocks.get(entry.block as usize).map(|s| s.as_str()) != Some(block) {
                continue;
            }
            if props.is_empty() {
                return Some(id as u32);
            }
            let map = parse_props(&entry.key);
            if props.iter().all(|(k, v)| map.get(k).copied() == Some(*v)) {
                return Some(id as u32);
            }
        }
        None
    }

    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Same block as `state` with the given variants overridden, keeping all other properties.
    pub fn state_with(&self, state: u32, overrides: &[(&str, &str)]) -> Option<u32> {
        let name = self.block_name(state)?;
        let mut props: Vec<(&str, &str)> = parse_props(self.variant_key(state)).into_iter().collect();
        for (key, value) in overrides {
            if let Some(slot) = props.iter_mut().find(|(k, _)| k == key) {
                slot.1 = value;
            } else {
                props.push((key, value));
            }
        }
        self.find_state(name, &props)
    }

    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }
}

/// Parse a blockstate property string (`facing=north,type=bottom`) into a map.
pub fn parse_props(key: &str) -> HashMap<&str, &str> {
    key.split(',')
        .filter_map(|kv| kv.trim().split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .collect()
}

/// Canonicalize a variant key so property order does not matter.
pub fn canonical_variant_key(key: &str) -> String {
    let mut parts: Vec<&str> = key.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    parts.sort_unstable();
    parts.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn table_loads() {
        let t = BlockStateTable::load();
        assert_eq!(t.len(), 37840);
        assert_eq!(t.block_name(0), Some("minecraft:air"));
        assert_eq!(t.block_name(1), Some("minecraft:stone"));
        assert_eq!(t.variant_key(8), "snowy=true");
    }
}
