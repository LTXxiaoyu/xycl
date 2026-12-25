//! ClientboundUpdateAdvancementsPacket (26.4): the advancement tree, its display
//! information and per-player criteria progress.
use std::collections::HashMap;

use crate::error::{Error, Result};
use crate::io::Reader;
use crate::items::read_stack_template_parts;
use crate::nbt::read_component;

const MAX_LIST: i32 = 65536;
pub const FRAME_TASK: i32 = 0;
pub const FRAME_CHALLENGE: i32 = 1;
pub const FRAME_GOAL: i32 = 2;

/// Display frame kind (`AdvancementType`): task, challenge or goal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvancementType { Task, Challenge, Goal }

impl AdvancementType {
    pub fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            0 => Self::Task,
            1 => Self::Challenge,
            2 => Self::Goal,
            _ => return None,
        })
    }

    pub fn id(self) -> i32 {
        match self { Self::Task => 0, Self::Challenge => 1, Self::Goal => 2 }
    }

    pub fn name(self) -> &'static str {
        match self { Self::Task => "task", Self::Challenge => "challenge", Self::Goal => "goal" }
    }
}

/// Display information for an advancement (title, description, icon, frame, toast flags).
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayInfo {
    pub title: String,
    pub description: String,
    pub icon_item: i32,
    pub icon_count: i32,
    pub frame: AdvancementType,
    pub background: Option<String>,
    pub show_toast: bool,
    pub hidden: bool,
}

/// Advancement definition as sent over the network (criteria and rewards are not sent).
#[derive(Clone, Debug, PartialEq)]
pub struct Advancement {
    pub parent: Option<String>,
    pub display: Option<DisplayInfo>,
    /// Requirement groups: outer groups must all have one satisfied criterion.
    pub requirements: Vec<Vec<String>>,
    pub sends_telemetry_event: bool,
}

/// One entry of the added-advancements list: identifier, definition and tree position.
#[derive(Clone, Debug, PartialEq)]
pub struct PositionedAdvancement {
    pub id: String,
    pub advancement: Advancement,
    pub x: f32,
    pub y: f32,
}

/// Per-criterion progress: criterion name -> obtained instant (epoch milliseconds) if done.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AdvancementProgress {
    pub criteria: HashMap<String, Option<i64>>,
}

impl AdvancementProgress {
    /// A criterion is done when the optional instant is present.
    pub fn is_done(&self, criterion: &str) -> bool {
        self.criteria.get(criterion).is_some_and(|obtained| obtained.is_some())
    }

    /// True when at least one criterion is done.
    pub fn has_progress(&self) -> bool {
        self.criteria.values().any(|obtained| obtained.is_some())
    }

    /// Number of requirement groups satisfied (a group is satisfied by any done criterion in it).
    pub fn count_completed(&self, advancement: &Advancement) -> usize {
        advancement
            .requirements
            .iter()
            .filter(|group| group.iter().any(|criterion| self.is_done(criterion)))
            .count()
    }

    /// Whole-advancement completion: non-empty requirements and every group satisfied.
    pub fn is_complete(&self, advancement: &Advancement) -> bool {
        !advancement.requirements.is_empty()
            && advancement
                .requirements
                .iter()
                .all(|group| group.iter().any(|criterion| self.is_done(criterion)))
    }
}

/// Decoded ClientboundUpdateAdvancementsPacket.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateAdvancements {
    pub reset: bool,
    pub added: Vec<PositionedAdvancement>,
    pub removed: Vec<String>,
    pub progress: HashMap<String, AdvancementProgress>,
    pub show_advancements: bool,
}

fn read_identifier(r: &mut Reader<'_>) -> Result<String> { r.read_utf(32767) }

fn read_count(r: &mut Reader<'_>, what: &str) -> Result<usize> {
    let count = r.read_varint()?;
    if !(0..=MAX_LIST).contains(&count) {
        return Err(Error::Protocol(format!("bad advancement {what} count {count}")));
    }
    Ok(count as usize)
}

/// Decode the optional display info of an advancement.
pub fn decode_display_info(r: &mut Reader<'_>) -> Result<DisplayInfo> {
    // DisplayInfo.serializeToNetwork: title, description, icon, frame, flags, optional background.
    let title = read_component(r)?;
    let description = read_component(r)?;
    let (icon_item, icon_count) = read_stack_template_parts(r, 0)?;
    let frame_id = r.read_varint()?;
    let frame = AdvancementType::from_id(frame_id)
        .ok_or_else(|| Error::Protocol(format!("unknown advancement frame {frame_id}")))?;
    let flags = r.read_i32()?;
    let background = if flags & 1 != 0 { Some(read_identifier(r)?) } else { None };
    Ok(DisplayInfo {
        title,
        description,
        icon_item,
        icon_count,
        frame,
        background,
        show_toast: flags & 2 != 0,
        hidden: flags & 4 != 0,
    })
}

/// Decode `Advancement.STREAM_CODEC` (sent inline for each added advancement).
pub fn decode_advancement(r: &mut Reader<'_>) -> Result<Advancement> {
    let parent = if r.read_bool()? { Some(read_identifier(r)?) } else { None };
    let display = if r.read_bool()? { Some(decode_display_info(r)?) } else { None };
    // AdvancementRequirements: list of list of criterion names.
    let group_count = read_count(r, "requirement group")?;
    let mut requirements = Vec::with_capacity(group_count);
    for _ in 0..group_count {
        let count = read_count(r, "criterion")?;
        let mut group = Vec::with_capacity(count);
        for _ in 0..count { group.push(r.read_utf(32767)?); }
        requirements.push(group);
    }
    let sends_telemetry_event = r.read_bool()?;
    Ok(Advancement { parent, display, requirements, sends_telemetry_event })
}

/// Decode `ClientboundUpdateAdvancementsPacket$PositionedAdvancement`:
/// AdvancementHolder (identifier + advancement), then x and y floats.
pub fn decode_positioned_advancement(r: &mut Reader<'_>) -> Result<PositionedAdvancement> {
    let id = read_identifier(r)?;
    let advancement = decode_advancement(r)?;
    let x = r.read_f32()?;
    let y = r.read_f32()?;
    Ok(PositionedAdvancement { id, advancement, x, y })
}

/// Decode `AdvancementProgress.STREAM_CODEC`: map of criterion name to optional instant.
pub fn decode_advancement_progress(r: &mut Reader<'_>) -> Result<AdvancementProgress> {
    let count = read_count(r, "progress")?;
    let mut criteria = HashMap::with_capacity(count);
    for _ in 0..count {
        let name = r.read_utf(32767)?;
        let obtained = if r.read_bool()? { Some(r.read_i64()?) } else { None };
        criteria.insert(name, obtained);
    }
    Ok(AdvancementProgress { criteria })
}

/// Decode ClientboundUpdateAdvancementsPacket (26.4):
/// reset flag, added list, removed identifiers, progress map, show-advancements flag.
pub fn decode_update_advancements(r: &mut Reader<'_>) -> Result<UpdateAdvancements> {
    let reset = r.read_bool()?;
    let added_count = read_count(r, "advancement")?;
    let mut added = Vec::with_capacity(added_count);
    for _ in 0..added_count { added.push(decode_positioned_advancement(r)?); }
    let removed_count = read_count(r, "removed")?;
    let mut removed = Vec::with_capacity(removed_count);
    for _ in 0..removed_count { removed.push(read_identifier(r)?); }
    let progress_count = read_count(r, "progress")?;
    let mut progress = HashMap::with_capacity(progress_count);
    for _ in 0..progress_count {
        let id = read_identifier(r)?;
        let entry = decode_advancement_progress(r)?;
        progress.insert(id, entry);
    }
    let show_advancements = r.read_bool()?;
    Ok(UpdateAdvancements { reset, added, removed, progress, show_advancements })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn write_identifier(w: &mut Writer, s: &str) { w.utf(s); }

    fn write_component(w: &mut Writer, text: &str) {
        // Network NBT: unnamed root, string tag payload (TAG_String = 8, u16 length, bytes).
        w.u8(8);
        w.u16(text.len() as u16);
        w.bytes(text.as_bytes());
    }

    fn write_display(w: &mut Writer, background: Option<&str>, frame: i32, flags: i32) {
        write_component(w, "Title");
        write_component(w, "Desc");
        // ItemStackTemplate: item id varint, count varint, component patch (count 0, added 0, removed 0).
        w.varint(42);
        w.varint(3);
        w.varint(0);
        w.varint(0);
        w.varint(frame);
        w.i32(flags);
        if let Some(bg) = background { write_identifier(w, bg); }
    }

    fn write_advancement(w: &mut Writer, display: bool) {
        w.bool(true);
        write_identifier(w, "minecraft:story/root");
        w.bool(display);
        if display { write_display(w, Some("minecraft:textures/gui/advancements/backgrounds/stone.png"), 0, 3); }
        w.varint(2);
        w.varint(1); w.utf("a");
        w.varint(2); w.utf("b"); w.utf("c");
        w.bool(false);
    }

    #[test]
    fn decode_update_advancements_packet() {
        let mut w = Writer::new();
        w.bool(true);
        w.varint(1);
        write_identifier(&mut w, "minecraft:story/root");
        write_advancement(&mut w, true);
        w.f32(0.5);
        w.f32(-1.25);
        w.varint(1);
        write_identifier(&mut w, "minecraft:story/old");
        w.varint(1);
        write_identifier(&mut w, "minecraft:story/root");
        w.varint(2);
        w.utf("a"); w.bool(true); w.i64(1_700_000_000_000);
        w.utf("b"); w.bool(false);
        w.bool(true);
        let bytes = w.into_vec();
        let update = decode_update_advancements(&mut Reader::new(&bytes)).unwrap();
        assert!(update.reset);
        assert!(update.show_advancements);
        assert_eq!(update.added.len(), 1);
        let entry = &update.added[0];
        assert_eq!(entry.id, "minecraft:story/root");
        assert_eq!(entry.x, 0.5);
        assert_eq!(entry.y, -1.25);
        assert_eq!(entry.advancement.parent.as_deref(), Some("minecraft:story/root"));
        let display = entry.advancement.display.as_ref().unwrap();
        assert_eq!(display.title, "Title");
        assert_eq!(display.description, "Desc");
        assert_eq!((display.icon_item, display.icon_count), (42, 3));
        assert_eq!(display.frame, AdvancementType::Task);
        assert!(display.show_toast);
        assert!(!display.hidden);
        assert_eq!(display.background.as_deref(), Some("minecraft:textures/gui/advancements/backgrounds/stone.png"));
        assert_eq!(entry.advancement.requirements, vec![vec!["a".to_string()], vec!["b".to_string(), "c".to_string()]]);
        assert_eq!(update.removed, vec!["minecraft:story/old".to_string()]);
        let progress = &update.progress["minecraft:story/root"];
        assert_eq!(progress.criteria["a"], Some(1_700_000_000_000));
        assert_eq!(progress.criteria["b"], None);
        assert!(!progress.is_complete(&entry.advancement));
        assert_eq!(progress.count_completed(&entry.advancement), 1);
    }

    #[test]
    fn display_flags_and_frames() {
        for (frame_id, frame) in [(0, AdvancementType::Task), (1, AdvancementType::Challenge), (2, AdvancementType::Goal)] {
            let mut w = Writer::new();
            write_display(&mut w, Some("minecraft:textures/gui/advancements/backgrounds/stone.png"), frame_id, 4 | 1);
            let bytes = w.into_vec();
            let display = decode_display_info(&mut Reader::new(&bytes)).unwrap();
            assert_eq!(display.frame, frame);
            assert!(!display.show_toast);
            assert!(display.hidden);
            assert!(display.background.is_some());
        }
        // Bad frame id is rejected.
        let mut w = Writer::new();
        write_display(&mut w, None, 7, 0);
        assert!(decode_display_info(&mut Reader::new(&w.into_vec())).is_err());
    }

    #[test]
    fn progress_completion_semantics() {
        let advancement = Advancement {
            parent: None,
            display: None,
            requirements: vec![vec!["a".into(), "b".into()], vec!["c".into()]],
            sends_telemetry_event: false,
        };
        let mut progress = AdvancementProgress::default();
        progress.criteria.insert("a".into(), Some(1));
        assert_eq!(progress.count_completed(&advancement), 1);
        assert!(!progress.is_complete(&advancement));
        progress.criteria.insert("c".into(), Some(2));
        assert!(progress.is_complete(&advancement));
        assert!(progress.has_progress());
        // Empty requirements never count as complete.
        let empty = Advancement { requirements: Vec::new(), ..advancement };
        assert!(!progress.is_complete(&empty));
    }

    #[test]
    fn decode_advancement_without_display_or_parent() {
        let mut w = Writer::new();
        w.bool(false);
        w.bool(false);
        w.varint(0);
        w.bool(true);
        let advancement = decode_advancement(&mut Reader::new(&w.into_vec())).unwrap();
        assert_eq!(advancement.parent, None);
        assert_eq!(advancement.display, None);
        assert!(advancement.requirements.is_empty());
        assert!(advancement.sends_telemetry_event);
    }

    #[test]
    fn reject_invalid_counts_and_frame() {
        // negative list count
        let mut w = Writer::new();
        w.bool(false);
        w.varint(-1);
        assert!(decode_update_advancements(&mut Reader::new(&w.into_vec())).is_err());
        // out-of-range frame id
        let mut w = Writer::new();
        write_display(&mut w, None, 42, 0);
        assert!(decode_display_info(&mut Reader::new(&w.into_vec())).is_err());
        // negative progress count
        let mut w = Writer::new();
        w.varint(-5);
        assert!(decode_advancement_progress(&mut Reader::new(&w.into_vec())).is_err());
    }
}
