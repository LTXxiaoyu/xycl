//! Item stack decoding for 26.4 play packets.
//!
//! An ItemStack on the wire is: count (VarInt), then when count > 0 the item id
//! (VarInt) followed by a DataComponentPatch: positive component count, negative
//! component count, each positive entry is (component type id, component value) and
//! each negative entry is just a component type id. Component values use the
//! component type's network codec. We decode the common ones and return a
//! descriptive error for anything else so callers can skip the packet safely.

use crate::builtin;
use crate::error::{Error, Result};
use crate::io::Reader;
use crate::nbt::read_component;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ItemStack {
    pub item_id: i32,
    pub count: i32,
    pub custom_name: Option<String>,
    pub item_name: Option<String>,
    pub damage: Option<i32>,
    pub max_damage: Option<i32>,
    pub item_model: Option<String>,
    pub glint: Option<bool>,
}

impl ItemStack {
    pub fn is_empty(&self) -> bool { self.count <= 0 }
    /// Identifier of the item, e.g. "minecraft:stone".
    pub fn item_id_name(&self) -> Option<&'static str> { builtin::item_name(self.item_id as u32) }
    /// Component patch type ids we know how to skip/parse.
    pub fn display_name(&self) -> Option<&str> {
        self.custom_name.as_deref().or(self.item_name.as_deref()).or_else(|| self.item_id_name())
    }
}

const MAX_COMPONENT_COUNT: i32 = 65536;

fn read_count(r: &mut Reader<'_>) -> Result<i32> {
    let n = r.read_varint()?;
    if !(0..=MAX_COMPONENT_COUNT).contains(&n) {
        return Err(Error::Protocol(format!("bad component list length {n}")));
    }
    Ok(n)
}

pub fn read_item_stack(r: &mut Reader<'_>) -> Result<ItemStack> {
    let count = r.read_varint()?;
    if count <= 0 {
        return Ok(ItemStack::default());
    }
    let item_id = r.read_varint()?;
    let mut stack = ItemStack { item_id, count, ..ItemStack::default() };
    read_component_patch(r, &mut stack, 0)?;
    Ok(stack)
}

fn read_component_patch(r: &mut Reader<'_>, stack: &mut ItemStack, depth: u32) -> Result<()> {
    if depth > 8 {
        return Err(Error::Protocol("item component nesting too deep".into()));
    }
    let positive = r.read_varint()?;
    let negative = r.read_varint()?;
    if positive < 0 || negative < 0 || positive > 1024 || negative > 1024 {
        return Err(Error::Protocol(format!("bad component patch counts {positive}/{negative}")));
    }
    for _ in 0..positive {
        let type_id = r.read_varint()?;
        read_component_value(r, type_id, stack, depth)?;
    }
    for _ in 0..negative {
        let _ = r.read_varint()?;
    }
    Ok(())
}

/// ItemStackTemplate: item id, count, component patch (no leading count gate).
pub(crate) fn read_stack_template(r: &mut Reader<'_>, depth: u32) -> Result<()> {
    let _item = r.read_varint()?;
    let _count = r.read_varint()?;
    let mut dummy = ItemStack::default();
    read_component_patch(r, &mut dummy, depth + 1)
}

fn read_effect_details(r: &mut Reader<'_>, depth: u32) -> Result<()> {
    let _amplifier = r.read_varint()?;
    let _duration = r.read_varint()?;
    let _ambient = r.read_bool()?;
    let _show_particles = r.read_bool()?;
    let _show_icon = r.read_bool()?;
    if r.read_bool()? {
        if depth > 4 { return Err(Error::Protocol("mob effect nesting too deep".into())); }
        read_effect_details(r, depth + 1)?;
    }
    Ok(())
}

fn read_component_value(r: &mut Reader<'_>, type_id: i32, stack: &mut ItemStack, depth: u32) -> Result<()> {
    match type_id {
        // Unit components carry no payload.
        4 | 20 | 34 | 121 => {}
        // Single VarInt: max_stack_size, max_damage, damage, damage_type holder,
        // rarity, additional_trade_cost, dye, map_id, map_post_processing,
        // ominous_bottle_amplifier, base_color.
        1 | 2 | 3 | 8 | 12 | 19 | 42 | 47 | 49 | 51 | 66 | 76 => {
            let v = r.read_varint()?;
            match type_id {
                2 => stack.max_damage = Some(v),
                3 => stack.damage = Some(v),
                _ => {}
            }
        }
        // minimum_attack_charge, potion_duration_scale
        7 | 55 => { let _ = r.read_f32()?; }
        // item_model, tooltip_style, note_block_sound
        10 | 35 | 74 => {
            let v = r.read_utf(32767)?;
            if type_id == 10 { stack.item_model = Some(v); }
        }
        21 => { stack.glint = Some(r.read_bool()?); }
        6 => { stack.custom_name = Some(read_component(r)?); }
        9 => { stack.item_name = Some(read_component(r)?); }
        // lore: list<Component>
        11 => {
            for _ in 0..read_count(r)? { let _ = read_component(r)?; }
        }
        // enchantments / stored_enchantments: map<Holder<Enchantment>, int>
        13 | 46 => {
            for _ in 0..read_count(r)? { let _ = r.read_varint()?; let _ = r.read_varint()?; }
        }
        // attribute_modifiers: list of (attribute, id, amount, operation, slot, display)
        16 => {
            for _ in 0..read_count(r)? {
                let _attribute = r.read_varint()?;
                let _id = r.read_utf(32767)?;
                let _amount = r.read_f64()?;
                let _operation = r.read_varint()?;
                let _slot = r.read_varint()?;
                match r.read_varint()? {
                    0 | 1 => {}
                    2 => { let _ = read_component(r)?; }
                    other => return Err(Error::Protocol(format!("bad attribute display type {other}"))),
                }
            }
        }
        // custom_model_data: floats, flags, strings, colors
        17 => {
            for _ in 0..read_count(r)? { let _ = r.read_f32()?; }
            for _ in 0..read_count(r)? { let _ = r.read_bool()?; }
            for _ in 0..read_count(r)? { let _ = r.read_utf(32767)?; }
            for _ in 0..read_count(r)? { let _ = r.read_i32()?; }
        }
        // tooltip_display: splitLines, hideTooltip, hidden component ids
        18 => {
            let _split = r.read_bool()?;
            let _hide = r.read_bool()?;
            for _ in 0..read_count(r)? { let _ = r.read_varint()?; }
        }
        // use_remainder: a single ItemStackTemplate
        25 => read_stack_template(r, depth)?,
        // dyed_color: raw big-endian RGB int
        48 => { let _rgb = r.read_i32()?; }
        // charged_projectiles / bundle_contents: list<ItemStackTemplate>
        52 | 53 => {
            for _ in 0..read_count(r)? { read_stack_template(r, depth)?; }
        }
        // potion_contents: optional potion, optional color, custom effects, optional name
        54 => {
            if r.read_bool()? { let _potion = r.read_varint()?; }
            if r.read_bool()? { let _color = r.read_i32()?; }
            for _ in 0..read_count(r)? {
                let _effect = r.read_varint()?;
                read_effect_details(r, depth)?;
            }
            if r.read_bool()? { let _name = r.read_utf(32767)?; }
        }
        // written_book_content: Filterable title, author, generation, pages, resolved
        58 => {
            let _title = r.read_utf(32)?;
            if r.read_bool()? { let _filtered = r.read_utf(32)?; }
            let _author = r.read_utf(32767)?;
            let _generation = r.read_varint()?;
            for _ in 0..read_count(r)? {
                let _ = read_component(r)?;
                if r.read_bool()? { let _ = read_component(r)?; }
            }
            let _resolved = r.read_bool()?;
        }
        // banner_patterns: BannerPatternLayers (list of (Holder<BannerPattern>, DyeColor))
        75 => {
            for _ in 0..read_count(r)? {
                let holder = r.read_varint()?;
                if holder == 0 {
                    // Inline holder: BannerPattern.DIRECT_STREAM_CODEC = Identifier + translation key.
                    let _asset = r.read_utf(32767)?;
                    let _translation = r.read_utf(32767)?;
                }
                let _color = r.read_varint()?;
            }
        }
        // block_state: map<String, String>
        79 => {
            for _ in 0..read_count(r)? { let _ = r.read_utf(32767)?; let _ = r.read_utf(32767)?; }
        }
        // container (shulker boxes, etc): list<optional ItemStackTemplate>
        78 => {
            for _ in 0..read_count(r)? {
                if r.read_bool()? { read_stack_template(r, depth)?; }
            }
        }
        other => return Err(Error::Protocol(format!("unsupported item component {other} (item {})", stack.item_id))),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    #[test]
    fn empty_stack_is_only_a_count() {
        let mut w = Writer::new(); w.varint(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert!(s.is_empty());
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn plain_stack_decodes_item_and_count() {
        let mut w = Writer::new();
        w.varint(5); w.varint(1); w.varint(0); w.varint(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.count, 5);
        assert_eq!(s.item_id_name(), Some("minecraft:stone"));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn custom_name_component_is_decoded() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(6);
        // Network NBT compound: { "text": "Sword" }
        w.u8(10);
        w.u8(8); w.u16(4); w.bytes(b"text");
        let name = "Sword";
        w.u16(name.len() as u16); w.bytes(name.as_bytes());
        w.u8(0); // TAG_End
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.custom_name.as_deref(), Some("Sword"));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn enchantments_and_lore_components_decode() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(2); w.varint(0);
        // lore (11): one component
        w.varint(11); w.varint(1); w.u8(10); w.u8(8); w.u16(4); w.bytes(b"text"); w.u16(4); w.bytes(b"Lore"); w.u8(0);
        // enchantments (13): one entry (enchantment id 3, level 2)
        w.varint(13); w.varint(1); w.varint(3); w.varint(2);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.item_id, 1);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn dyed_color_uses_four_byte_int() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(48); w.i32(0x00FF00);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.count, 1);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn tooltip_display_skips_component_list() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(18); w.bool(true); w.bool(false); w.varint(2); w.varint(13); w.varint(16);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert!(s.item_id_name().is_some());
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn unknown_component_is_reported() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0); w.varint(80);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let err = read_item_stack(&mut r).unwrap_err().to_string();
        assert!(err.contains("unsupported item component 80"), "{err}");
    }

    #[test]
    fn banner_patterns_component_decodes() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        // banner_patterns (75): two layers, first a registry holder (id 6 -> varint 7), second inline (varint 0 + id + key)
        w.varint(75); w.varint(2);
        w.varint(7); w.varint(14);
        w.varint(0); w.utf("creeper"); w.utf("block.minecraft.banner.creeper"); w.varint(15);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.item_id, 1);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn container_component_decodes_optional_templates() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        // container (78): two slots, first present (stone x3, no component patch), second empty
        w.varint(78); w.varint(2);
        w.bool(true); w.varint(1); w.varint(3); w.varint(0); w.varint(0);
        w.bool(false);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.item_id, 1);
        assert_eq!(r.remaining(), 0);
    }
}
