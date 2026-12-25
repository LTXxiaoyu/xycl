//! ClientboundAwardStatsPacket (26.4): per-stat counters keyed by (stat type id, value id).
use crate::error::{Error, Result};
use crate::io::Reader;

const MAX_STAT_ENTRIES: i32 = 65536;

/// One stat counter from an AWARD_STATS packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatEntry {
    /// Registry id of the stat type (for example custom_stat, killed_mob_type, mined).
    pub stat_type: i32,
    /// Registry id inside the stat type's value registry (ignored for single-value types).
    pub value_id: i32,
    /// Counter value.
    pub value: i32,
}

/// Decode the stat map: a VarInt entry count, then each entry as three VarInts
/// (stat type registry id, stat value registry id, value).
pub fn decode_award_stats(r: &mut Reader<'_>) -> Result<Vec<StatEntry>> {
    let count = r.read_varint()?;
    if !(0..=MAX_STAT_ENTRIES).contains(&count) {
        return Err(Error::Protocol(format!("bad stat entry count {count}")));
    }
    let mut entries = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let stat_type = r.read_varint()?;
        let value_id = r.read_varint()?;
        let value = r.read_varint()?;
        entries.push(StatEntry { stat_type, value_id, value });
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    #[test]
    fn decode_award_stats_entries() {
        let mut w = Writer::new();
        w.varint(2);
        w.varint(1); w.varint(0); w.varint(42);
        w.varint(8); w.varint(53); w.varint(1000);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let entries = decode_award_stats(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(entries, vec![
            StatEntry { stat_type: 1, value_id: 0, value: 42 },
            StatEntry { stat_type: 8, value_id: 53, value: 1000 },
        ]);
    }

    #[test]
    fn decode_award_stats_empty_and_rejects_bad_count() {
        let mut w = Writer::new();
        w.varint(0);
        assert!(decode_award_stats(&mut Reader::new(&w.into_vec())).unwrap().is_empty());
        let mut w = Writer::new();
        w.varint(MAX_STAT_ENTRIES + 1);
        assert!(decode_award_stats(&mut Reader::new(&w.into_vec())).is_err());
        // truncated entry
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(2);
        assert!(decode_award_stats(&mut Reader::new(&w.into_vec())).is_err());
    }
}
