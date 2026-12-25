//! 26.4 recipe sync packets: UPDATE_RECIPES, RECIPE_BOOK_ADD, PLACE_GHOST_RECIPE.
//!
//! Field orders follow the 26.4 network format: each slot/recipe display starts with
//! its registry id and then carries the variant payload.

use crate::error::{Error, Result};
use crate::io::Reader;
use crate::items::read_stack_template_parts;
use crate::nbt::read_component;

const MAX_SLOT_DISPLAY_DEPTH: u32 = 32;
const MAX_LIST: i32 = 65_536;

fn read_len(r: &mut Reader<'_>, what: &str, max: i32) -> Result<usize> {
    let n = r.read_varint()?;
    if !(0..=max).contains(&n) {
        return Err(Error::Protocol(format!("bad {what} count {n}")));
    }
    Ok(n as usize)
}

/// HolderSet<Item>: either a named item tag or a direct list of item holder ids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemHolderSet {
    Tag(String),
    Ids(Vec<i32>),
}

/// ByteBufCodecs.holderSet(ITEM): VarInt n; 0 = named tag Identifier, otherwise n-1 holder ids.
pub fn decode_item_holder_set(r: &mut Reader<'_>) -> Result<ItemHolderSet> {
    let n = r.read_varint()?;
    if n == 0 {
        return Ok(ItemHolderSet::Tag(r.read_utf(32767)?));
    }
    if n < 0 || n - 1 > MAX_LIST {
        return Err(Error::Protocol(format!("bad item holder set size {n}")));
    }
    let mut ids = Vec::with_capacity((n - 1) as usize);
    for _ in 0..n - 1 {
        ids.push(r.read_varint()?);
    }
    Ok(ItemHolderSet::Ids(ids))
}

/// ByteBufCodecs.holder(TRIM_PATTERN, direct): VarInt 0 = inline direct value, otherwise id-1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrimPatternHolder {
    Registry(i32),
    Inline { asset_id: String, description: String, decal: bool },
}

fn decode_trim_pattern_holder(r: &mut Reader<'_>) -> Result<TrimPatternHolder> {
    let id = r.read_varint()?;
    if id < 0 {
        return Err(Error::Protocol(format!("bad trim pattern holder {id}")));
    }
    if id == 0 {
        return Ok(TrimPatternHolder::Inline {
            asset_id: r.read_utf(32767)?,
            description: read_component(r)?,
            decal: r.read_bool()?,
        });
    }
    Ok(TrimPatternHolder::Registry(id - 1))
}

/// SlotDisplay (registry id + variant payload).
#[derive(Clone, Debug, PartialEq)]
pub enum SlotDisplay {
    Empty,
    AnyFuel,
    WithAnyPotion(Box<SlotDisplay>),
    OnlyWithComponent { source: Box<SlotDisplay>, component: i32 },
    Item(i32),
    ItemStack { item_id: i32, count: i32 },
    Tag(ItemHolderSet),
    Dyed { dye: Box<SlotDisplay>, target: Box<SlotDisplay> },
    SmithingTrim { base: Box<SlotDisplay>, material: Box<SlotDisplay>, pattern: TrimPatternHolder },
    WithRemainder { input: Box<SlotDisplay>, remainder: Box<SlotDisplay> },
    Composite(Vec<SlotDisplay>),
}

pub fn decode_slot_display(r: &mut Reader<'_>) -> Result<SlotDisplay> {
    decode_slot_display_depth(r, 0)
}

fn decode_slot_display_depth(r: &mut Reader<'_>, depth: u32) -> Result<SlotDisplay> {
    if depth > MAX_SLOT_DISPLAY_DEPTH {
        return Err(Error::Protocol("slot display nesting too deep".into()));
    }
    let id = r.read_varint()?;
    let next = |r: &mut Reader<'_>| decode_slot_display_depth(r, depth + 1);
    Ok(match id {
        0 => SlotDisplay::Empty,
        1 => SlotDisplay::AnyFuel,
        2 => SlotDisplay::WithAnyPotion(Box::new(next(r)?)),
        3 => {
            let source = Box::new(next(r)?);
            let component = r.read_varint()?;
            SlotDisplay::OnlyWithComponent { source, component }
        }
        4 => SlotDisplay::Item(r.read_varint()?),
        5 => {
            let (item_id, count) = read_stack_template_parts(r, depth)?;
            SlotDisplay::ItemStack { item_id, count }
        }
        6 => SlotDisplay::Tag(decode_item_holder_set(r)?),
        7 => {
            let dye = Box::new(next(r)?);
            let target = Box::new(next(r)?);
            SlotDisplay::Dyed { dye, target }
        }
        8 => {
            let base = Box::new(next(r)?);
            let material = Box::new(next(r)?);
            let pattern = decode_trim_pattern_holder(r)?;
            SlotDisplay::SmithingTrim { base, material, pattern }
        }
        9 => {
            let input = Box::new(next(r)?);
            let remainder = Box::new(next(r)?);
            SlotDisplay::WithRemainder { input, remainder }
        }
        10 => {
            let n = read_len(r, "slot display", MAX_LIST)?;
            let mut contents = Vec::with_capacity(n);
            for _ in 0..n {
                contents.push(next(r)?);
            }
            SlotDisplay::Composite(contents)
        }
        other => return Err(Error::Protocol(format!("unknown slot display type {other}"))),
    })
}

fn decode_slot_display_list(r: &mut Reader<'_>, what: &str) -> Result<Vec<SlotDisplay>> {
    let n = read_len(r, what, MAX_LIST)?;
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push(decode_slot_display(r)?);
    }
    Ok(out)
}

/// RecipeDisplay (registry id + variant payload).
#[derive(Clone, Debug, PartialEq)]
pub enum RecipeDisplay {
    Shapeless { ingredients: Vec<SlotDisplay>, result: SlotDisplay, crafting_station: SlotDisplay },
    Shaped { width: i32, height: i32, ingredients: Vec<SlotDisplay>, result: SlotDisplay, crafting_station: SlotDisplay },
    Furnace { ingredient: SlotDisplay, fuel: SlotDisplay, result: SlotDisplay, crafting_station: SlotDisplay, duration: i32, experience: f32 },
    Stonecutter { input: SlotDisplay, result: SlotDisplay, crafting_station: SlotDisplay },
    Smithing { template: SlotDisplay, base: SlotDisplay, addition: SlotDisplay, result: SlotDisplay, crafting_station: SlotDisplay },
}

pub fn decode_recipe_display(r: &mut Reader<'_>) -> Result<RecipeDisplay> {
    let id = r.read_varint()?;
    Ok(match id {
        0 => RecipeDisplay::Shapeless {
            ingredients: decode_slot_display_list(r, "shapeless ingredient")?,
            result: decode_slot_display(r)?,
            crafting_station: decode_slot_display(r)?,
        },
        1 => {
            let width = r.read_varint()?;
            let height = r.read_varint()?;
            if !(1..=128).contains(&width) || !(1..=128).contains(&height) {
                return Err(Error::Protocol(format!("bad shaped recipe dimensions {width}x{height}")));
            }
            let ingredients = decode_slot_display_list(r, "shaped ingredient")?;
            let expected = width as i64 * height as i64;
            if ingredients.len() as i64 != expected {
                return Err(Error::Protocol(format!("shaped recipe ingredient count {} != {expected}", ingredients.len())));
            }
            RecipeDisplay::Shaped {
                width, height, ingredients,
                result: decode_slot_display(r)?,
                crafting_station: decode_slot_display(r)?,
            }
        }
        2 => RecipeDisplay::Furnace {
            ingredient: decode_slot_display(r)?,
            fuel: decode_slot_display(r)?,
            result: decode_slot_display(r)?,
            crafting_station: decode_slot_display(r)?,
            duration: r.read_varint()?,
            experience: r.read_f32()?,
        },
        3 => RecipeDisplay::Stonecutter {
            input: decode_slot_display(r)?,
            result: decode_slot_display(r)?,
            crafting_station: decode_slot_display(r)?,
        },
        4 => RecipeDisplay::Smithing {
            template: decode_slot_display(r)?,
            base: decode_slot_display(r)?,
            addition: decode_slot_display(r)?,
            result: decode_slot_display(r)?,
            crafting_station: decode_slot_display(r)?,
        },
        other => return Err(Error::Protocol(format!("unknown recipe display type {other}"))),
    })
}

/// RecipeDisplayEntry: id, display, OptionalInt group, category id, Optional<list<Ingredient>>.
/// OPTIONAL_VAR_INT is a single VarInt: 0 means empty, otherwise the value is stored as value + 1.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeDisplayEntry {
    pub id: i32,
    pub display: RecipeDisplay,
    pub group: Option<i32>,
    pub category: i32,
    pub crafting_requirements: Option<Vec<ItemHolderSet>>,
}

pub fn decode_recipe_display_entry(r: &mut Reader<'_>) -> Result<RecipeDisplayEntry> {
    let id = r.read_varint()?;
    let display = decode_recipe_display(r)?;
    let group = match r.read_varint()? {
        0 => None,
        g => Some(g - 1),
    };
    let category = r.read_varint()?;
    let crafting_requirements = if r.read_bool()? {
        let n = read_len(r, "crafting requirement", 64)?;
        let mut ingredients = Vec::with_capacity(n);
        for _ in 0..n {
            ingredients.push(decode_item_holder_set(r)?);
        }
        Some(ingredients)
    } else {
        None
    };
    Ok(RecipeDisplayEntry { id, display, group, category, crafting_requirements })
}

/// RECIPE_BOOK_ADD entry: RecipeDisplayEntry followed by flags byte.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeBookEntry {
    pub display: RecipeDisplayEntry,
    pub flags: u8,
}

impl RecipeBookEntry {
    pub const FLAG_NOTIFICATION: u8 = 1;
    pub const FLAG_HIGHLIGHT: u8 = 2;

    pub fn notification(&self) -> bool { self.flags & Self::FLAG_NOTIFICATION != 0 }
    pub fn highlight(&self) -> bool { self.flags & Self::FLAG_HIGHLIGHT != 0 }
}

/// ClientboundRecipeBookAddPacket: list<Entry>, then replace flag.
pub fn decode_recipe_book_add(r: &mut Reader<'_>) -> Result<(Vec<RecipeBookEntry>, bool)> {
    let n = read_len(r, "recipe book entry", MAX_LIST)?;
    let mut entries = Vec::with_capacity(n);
    for _ in 0..n {
        let display = decode_recipe_display_entry(r)?;
        let flags = r.read_u8()?;
        entries.push(RecipeBookEntry { display, flags });
    }
    let replace = r.read_bool()?;
    Ok((entries, replace))
}

/// PLACE_GHOST_RECIPE: container id (VarInt) + RecipeDisplay.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceGhostRecipe {
    pub container_id: i32,
    pub display: RecipeDisplay,
}

pub fn decode_place_ghost_recipe(r: &mut Reader<'_>) -> Result<PlaceGhostRecipe> {
    Ok(PlaceGhostRecipe { container_id: r.read_varint()?, display: decode_recipe_display(r)? })
}

/// SelectableRecipe.SingleInputEntry (no recipe codec): Ingredient + SlotDisplay result.
#[derive(Clone, Debug, PartialEq)]
pub struct SingleInputEntry {
    pub input: ItemHolderSet,
    pub result: SlotDisplay,
}

/// UPDATE_RECIPES: map<ResourceKey, list<Item holder id>>, then stonecutter entries.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateRecipes {
    pub item_sets: Vec<(String, Vec<i32>)>,
    pub stonecutter_recipes: Vec<SingleInputEntry>,
}

pub fn decode_update_recipes(r: &mut Reader<'_>) -> Result<UpdateRecipes> {
    let sets = read_len(r, "recipe property set", 4096)?;
    let mut item_sets = Vec::with_capacity(sets);
    for _ in 0..sets {
        let key = r.read_utf(32767)?;
        let n = read_len(r, "recipe property item", MAX_LIST)?;
        let mut ids = Vec::with_capacity(n);
        for _ in 0..n {
            ids.push(r.read_varint()?);
        }
        item_sets.push((key, ids));
    }
    let n = read_len(r, "stonecutter recipe", MAX_LIST)?;
    let mut stonecutter_recipes = Vec::with_capacity(n);
    for _ in 0..n {
        stonecutter_recipes.push(SingleInputEntry {
            input: decode_item_holder_set(r)?,
            result: decode_slot_display(r)?,
        });
    }
    Ok(UpdateRecipes { item_sets, stonecutter_recipes })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn slot_item(w: &mut Writer, item: i32) { w.varint(4); w.varint(item); }
    fn slot_stack(w: &mut Writer, item: i32, count: i32) {
        w.varint(5); w.varint(item); w.varint(count);
        w.varint(0); w.varint(0);
    }
    fn slot_tag(w: &mut Writer, ids: &[i32]) {
        w.varint(6); w.varint(ids.len() as i32 + 1);
        for id in ids { w.varint(*id); }
    }
    fn slot_named_tag(w: &mut Writer) { w.varint(6); w.varint(0); w.utf("minecraft:planks"); }
    fn holder_ids(w: &mut Writer, ids: &[i32]) {
        w.varint(ids.len() as i32 + 1);
        for id in ids { w.varint(*id); }
    }
    fn holder_named(w: &mut Writer, name: &str) { w.varint(0); w.utf(name); }
    fn shapeless(w: &mut Writer) {
        w.varint(0); w.varint(1); slot_item(w, 1); slot_item(w, 2); slot_item(w, 3);
    }
    fn stonecutter(w: &mut Writer) {
        w.varint(3); slot_item(w, 6); slot_item(w, 7); slot_item(w, 8);
    }
    fn description_nbt(w: &mut Writer, text: &str) {
        w.u8(10);
        w.u8(8); w.u16(4); w.bytes(b"text");
        w.u16(text.len() as u16); w.bytes(text.as_bytes());
        w.u8(0);
    }

    #[test]
    fn slot_displays_decode_all_variants() {
        let mut w = Writer::new();
        w.varint(10); w.varint(12);
        w.varint(0);
        w.varint(1);
        w.varint(2); slot_item(&mut w, 5);
        w.varint(3); slot_item(&mut w, 6); w.varint(32);
        slot_item(&mut w, 7);
        slot_stack(&mut w, 8, 9);
        slot_tag(&mut w, &[10, 11]);
        slot_named_tag(&mut w);
        w.varint(7); slot_item(&mut w, 12); slot_item(&mut w, 13);
        w.varint(9); slot_item(&mut w, 14); slot_item(&mut w, 15);
        w.varint(8); slot_item(&mut w, 16); slot_item(&mut w, 17);
        w.varint(1);
        w.varint(8); slot_item(&mut w, 16); slot_item(&mut w, 17);
        w.varint(0); w.utf("minecraft:spire"); description_nbt(&mut w, "Spire"); w.bool(true);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let got = decode_slot_display(&mut r).unwrap();
        assert_eq!(got, SlotDisplay::Composite(vec![
            SlotDisplay::Empty,
            SlotDisplay::AnyFuel,
            SlotDisplay::WithAnyPotion(Box::new(SlotDisplay::Item(5))),
            SlotDisplay::OnlyWithComponent { source: Box::new(SlotDisplay::Item(6)), component: 32 },
            SlotDisplay::Item(7),
            SlotDisplay::ItemStack { item_id: 8, count: 9 },
            SlotDisplay::Tag(ItemHolderSet::Ids(vec![10, 11])),
            SlotDisplay::Tag(ItemHolderSet::Tag("minecraft:planks".into())),
            SlotDisplay::Dyed { dye: Box::new(SlotDisplay::Item(12)), target: Box::new(SlotDisplay::Item(13)) },
            SlotDisplay::WithRemainder { input: Box::new(SlotDisplay::Item(14)), remainder: Box::new(SlotDisplay::Item(15)) },
            SlotDisplay::SmithingTrim {
                base: Box::new(SlotDisplay::Item(16)),
                material: Box::new(SlotDisplay::Item(17)),
                pattern: TrimPatternHolder::Registry(0),
            },
            SlotDisplay::SmithingTrim {
                base: Box::new(SlotDisplay::Item(16)),
                material: Box::new(SlotDisplay::Item(17)),
                pattern: TrimPatternHolder::Inline {
                    asset_id: "minecraft:spire".into(),
                    description: "Spire".into(),
                    decal: true,
                },
            },
        ]));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn recipe_displays_decode_all_variants() {
        let mut w = Writer::new();
        shapeless(&mut w);
        w.varint(1); w.varint(2); w.varint(2);
        w.varint(4);
        for item in 1..=4 { slot_item(&mut w, item); }
        slot_item(&mut w, 9); slot_item(&mut w, 10);
        w.varint(2); slot_stack(&mut w, 1, 1); w.varint(1); slot_item(&mut w, 4); slot_item(&mut w, 5);
        w.varint(200); w.f32(0.5);
        stonecutter(&mut w);
        w.varint(4);
        for item in 9..=13 { slot_item(&mut w, item); }
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let expected = [
            RecipeDisplay::Shapeless {
                ingredients: vec![SlotDisplay::Item(1)],
                result: SlotDisplay::Item(2),
                crafting_station: SlotDisplay::Item(3),
            },
            RecipeDisplay::Shaped {
                width: 2, height: 2,
                ingredients: vec![SlotDisplay::Item(1), SlotDisplay::Item(2), SlotDisplay::Item(3), SlotDisplay::Item(4)],
                result: SlotDisplay::Item(9),
                crafting_station: SlotDisplay::Item(10),
            },
            RecipeDisplay::Furnace {
                ingredient: SlotDisplay::ItemStack { item_id: 1, count: 1 },
                fuel: SlotDisplay::AnyFuel,
                result: SlotDisplay::Item(4),
                crafting_station: SlotDisplay::Item(5),
                duration: 200,
                experience: 0.5,
            },
            RecipeDisplay::Stonecutter {
                input: SlotDisplay::Item(6),
                result: SlotDisplay::Item(7),
                crafting_station: SlotDisplay::Item(8),
            },
            RecipeDisplay::Smithing {
                template: SlotDisplay::Item(9),
                base: SlotDisplay::Item(10),
                addition: SlotDisplay::Item(11),
                result: SlotDisplay::Item(12),
                crafting_station: SlotDisplay::Item(13),
            },
        ];
        for want in expected {
            assert_eq!(decode_recipe_display(&mut r).unwrap(), want);
        }
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn recipe_book_add_decodes_entries_flags_and_replace() {
        let mut w = Writer::new();
        w.varint(2);
        w.varint(100); shapeless(&mut w);
        w.varint(0); w.varint(1);
        w.bool(true); w.varint(1); holder_named(&mut w, "minecraft:planks");
        w.u8(3);
        w.varint(101); stonecutter(&mut w);
        w.varint(8); w.varint(0);
        w.bool(false); w.u8(0);
        w.bool(true);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let (entries, replace) = decode_recipe_book_add(&mut r).unwrap();
        assert!(replace);
        assert_eq!(entries.len(), 2);
        assert_eq!(r.remaining(), 0);
        let first = &entries[0];
        assert_eq!(first.display.id, 100);
        assert_eq!(first.flags, 3);
        assert!(first.notification() && first.highlight());
        assert_eq!(first.display.group, None);
        assert_eq!(first.display.category, 1);
        assert_eq!(first.display.crafting_requirements, Some(vec![ItemHolderSet::Tag("minecraft:planks".into())]));
        assert!(matches!(first.display.display, RecipeDisplay::Shapeless { .. }));
        let second = &entries[1];
        assert_eq!(second.display.id, 101);
        assert_eq!(second.display.group, Some(7));
        assert_eq!(second.display.crafting_requirements, None);
        assert!(!second.notification() && !second.highlight());
        assert!(matches!(second.display.display, RecipeDisplay::Stonecutter { .. }));
    }

    #[test]
    fn update_recipes_decodes_property_sets_and_stonecutter_entries() {
        let mut w = Writer::new();
        w.varint(1);
        w.utf("minecraft:furnace_input"); w.varint(3); w.varint(1); w.varint(2); w.varint(3);
        w.varint(2);
        holder_ids(&mut w, &[5, 6]); slot_stack(&mut w, 7, 2);
        holder_named(&mut w, "minecraft:planks"); slot_item(&mut w, 8);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let got = decode_update_recipes(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(got.item_sets, vec![("minecraft:furnace_input".to_string(), vec![1, 2, 3])]);
        assert_eq!(got.stonecutter_recipes, vec![
            SingleInputEntry { input: ItemHolderSet::Ids(vec![5, 6]), result: SlotDisplay::ItemStack { item_id: 7, count: 2 } },
            SingleInputEntry { input: ItemHolderSet::Tag("minecraft:planks".into()), result: SlotDisplay::Item(8) },
        ]);
    }

    #[test]
    fn place_ghost_recipe_decodes_container_and_display() {
        let mut w = Writer::new();
        w.varint(5); stonecutter(&mut w);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        assert_eq!(decode_place_ghost_recipe(&mut r).unwrap(), PlaceGhostRecipe {
            container_id: 5,
            display: RecipeDisplay::Stonecutter {
                input: SlotDisplay::Item(6),
                result: SlotDisplay::Item(7),
                crafting_station: SlotDisplay::Item(8),
            },
        });
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn recipe_decoders_reject_invalid_input() {
        let mut w = Writer::new(); w.varint(99);
        let buf = w.into_vec();
        let err = decode_slot_display(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("unknown slot display type 99"), "{err}");

        let mut w = Writer::new(); w.varint(-1);
        let buf = w.into_vec();
        let err = decode_item_holder_set(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("bad item holder set size"), "{err}");

        let mut w = Writer::new(); w.varint(100_000);
        let buf = w.into_vec();
        let err = decode_recipe_book_add(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("bad recipe book entry count"), "{err}");

        let mut w = Writer::new();
        w.varint(1); w.varint(2); w.varint(2); w.varint(3);
        for item in 1..=3 { slot_item(&mut w, item); }
        slot_item(&mut w, 4); slot_item(&mut w, 5);
        let buf = w.into_vec();
        let err = decode_recipe_display(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("shaped recipe ingredient count 3 != 4"), "{err}");

        let err = decode_slot_display(&mut Reader::new(&[4])).unwrap_err().to_string();
        assert!(err.contains("truncated"), "{err}");
    }

    #[test]
    fn slot_display_nesting_is_bounded() {
        let mut w = Writer::new();
        for _ in 0..40 { w.varint(2); }
        w.varint(0);
        let buf = w.into_vec();
        let err = decode_slot_display(&mut Reader::new(&buf)).unwrap_err().to_string();
        assert!(err.contains("slot display nesting too deep"), "{err}");
    }
}
