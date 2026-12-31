//! Item stack decoding for 26.4 play packets.
//!
//! An ItemStack on the wire is: count (VarInt), then when count > 0 the item id
//! (VarInt) followed by a DataComponentPatch: positive component count, negative
//! component count, each positive entry is (component type id, component value) and
//! each negative entry is just a component type id. Component values use the
//! component type's network codec. Every network-synchronized component we know is
//! decoded (values we do not surface are skipped); unknown ids return a descriptive
//! error so callers can skip the packet safely.

use crate::builtin;
use crate::error::{Error, Result};
use crate::io::Reader;
use crate::nbt::{read_component, read_nbt};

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
    /// Held map id from the `map_id` component (type 49).
    pub map_id: Option<i32>,
    /// `map_post_processing` component (type 51): 0 = LOCK, 1 = SCALE.
    pub map_post_processing: Option<i32>,
    /// `provides_banner_patterns` component (type 68): banner patterns unlocked by a pattern item.
    pub banner_pattern_provider: Option<crate::recipe::ItemHolderSet>,
    pub firework_explosion: Option<crate::drops::LocalFireworkExplosion>,
    pub fireworks: Option<crate::drops::LocalFireworks>,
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
    read_stack_template_parts(r, depth).map(|_| ())
}

/// ItemStackTemplate returning its item id and count; skips the component patch.
pub(crate) fn read_stack_template_parts(r: &mut Reader<'_>, depth: u32) -> Result<(i32, i32)> {
    let item = r.read_varint()?;
    let count = r.read_varint()?;
    let mut dummy = ItemStack::default();
    read_component_patch(r, &mut dummy, depth + 1)?;
    Ok((item, count))
}

/// ItemCost: item holder id, required count, then a DataComponentExactPredicate
/// (a list of typed component values). Components are validated but not kept.
pub(crate) fn read_item_cost(r: &mut Reader<'_>) -> Result<(i32, i32)> {
    let item = r.read_varint()?;
    let count = r.read_varint()?;
    let components = r.read_varint()?;
    if !(0..=1024).contains(&components) {
        return Err(Error::Protocol(format!("bad item cost component count {components}")));
    }
    let mut dummy = ItemStack::default();
    for _ in 0..components {
        let type_id = r.read_varint()?;
        read_component_value(r, type_id, &mut dummy, 0)?;
    }
    Ok((item, count))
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

// ---- Shared codec helpers (Holder / HolderSet / optional / nullable values) ----

/// HolderSet wire form: VarInt n; 0 means an inline tag Identifier, otherwise n-1 registry ids.
fn read_holder_set(r: &mut Reader<'_>) -> Result<()> {
    let n = r.read_varint()?;
    if n <= 0 {
        let _tag = r.read_utf(32767)?;
    } else {
        for _ in 0..n - 1 { let _ = r.read_varint()?; }
    }
    Ok(())
}

/// SoundEvent.STREAM_CODEC: Holder<SoundEvent> (0 = direct Identifier + optional fixed range).
fn read_sound_holder(r: &mut Reader<'_>) -> Result<()> {
    let id = r.read_varint()?;
    if id == 0 {
        let _ = r.read_utf(32767)?;
        if r.read_bool()? { let _ = r.read_f32()?; }
    }
    Ok(())
}

fn read_optional_sound(r: &mut Reader<'_>) -> Result<()> {
    if r.read_bool()? { read_sound_holder(r)?; }
    Ok(())
}

fn read_trim_material_holder(r: &mut Reader<'_>) -> Result<()> {
    if r.read_varint()? == 0 {
        let _palette = r.read_utf(32767)?;
        let _description = read_component(r)?;
    }
    Ok(())
}

fn read_trim_pattern_holder(r: &mut Reader<'_>) -> Result<()> {
    if r.read_varint()? == 0 {
        let _asset = r.read_utf(32767)?;
        let _description = read_component(r)?;
        let _decal = r.read_bool()?;
    }
    Ok(())
}

fn read_instrument_holder(r: &mut Reader<'_>) -> Result<()> {
    if r.read_varint()? == 0 {
        read_sound_holder(r)?;
        let _use_duration = r.read_f32()?;
        let _range = r.read_f32()?;
        let _damage = r.read_varint()?;
        let _description = read_component(r)?;
    }
    Ok(())
}

fn read_jukebox_holder(r: &mut Reader<'_>) -> Result<()> {
    if r.read_varint()? == 0 {
        read_sound_holder(r)?;
        let _description = read_component(r)?;
        let _length = r.read_f32()?;
        let _comparator = r.read_varint()?;
    }
    Ok(())
}

fn read_painting_holder(r: &mut Reader<'_>) -> Result<()> {
    if r.read_varint()? == 0 {
        let _width = r.read_varint()?;
        let _height = r.read_varint()?;
        let _asset = r.read_utf(32767)?;
        if r.read_bool()? { let _title = read_component(r)?; }
        if r.read_bool()? { let _author = read_component(r)?; }
    }
    Ok(())
}

fn read_consume_effect(r: &mut Reader<'_>, depth: u32) -> Result<()> {
    let kind = r.read_varint()?;
    match kind {
        0 => {
            for _ in 0..read_count(r)? {
                let _effect = r.read_varint()?;
                read_effect_details(r, depth)?;
            }
            let _probability = r.read_f32()?;
        }
        1 => read_holder_set(r)?,
        2 => {}
        3 => { let _diameter = r.read_f32()?; let _particles = r.read_bool()?; }
        4 => read_sound_holder(r)?,
        other => return Err(Error::Protocol(format!("bad consume effect type {other}"))),
    }
    Ok(())
}

fn read_resolvable_int(r: &mut Reader<'_>) -> Result<()> {
    if r.read_bool()? { let _ = r.read_i32()?; } else { let _ = r.read_utf(32767)?; }
    Ok(())
}

fn read_resolvable_float(r: &mut Reader<'_>) -> Result<()> {
    if r.read_bool()? { let _ = r.read_f32()?; } else { let _ = r.read_utf(32767)?; }
    Ok(())
}

fn read_i32_list(r: &mut Reader<'_>) -> Result<()> {
    for _ in 0..read_count(r)? { let _ = r.read_i32()?; }
    Ok(())
}

fn read_i32_vec(r: &mut Reader<'_>) -> Result<Vec<i32>> {
    let count = read_count(r)?;
    let mut values = Vec::with_capacity(count as usize);
    for _ in 0..count { values.push(r.read_i32()?); }
    Ok(values)
}

fn read_firework_explosion(r: &mut Reader<'_>) -> Result<crate::drops::LocalFireworkExplosion> {
    let shape = r.read_varint()?;
    let colors = read_i32_vec(r)?;
    let fade_colors = read_i32_vec(r)?;
    let has_trail = r.read_bool()?;
    let has_twinkle = r.read_bool()?;
    Ok(crate::drops::LocalFireworkExplosion { shape, colors, fade_colors, has_trail, has_twinkle })
}

fn read_property_map(r: &mut Reader<'_>) -> Result<()> {
    for _ in 0..read_count(r)? {
        let _name = r.read_utf(32767)?;
        let _value = r.read_utf(32767)?;
        if r.read_bool()? {
            let _signature = r.read_utf(1024)?;
        }
    }
    Ok(())
}

/// ResolvableProfile.STREAM_CODEC: a complete GameProfile (uuid, name, properties)
/// or a partial profile (optional name/uuid plus properties).
pub(crate) fn read_resolvable_profile(r: &mut Reader<'_>) -> Result<()> {
    if r.read_bool()? {
        let _uuid = r.read_uuid()?;
        let _name = r.read_utf(16)?;
        read_property_map(r)?;
    } else {
        if r.read_bool()? { let _name = r.read_utf(16)?; }
        if r.read_bool()? { let _uuid = r.read_uuid()?; }
        read_property_map(r)?;
    }
    Ok(())
}

/// PlayerSkin.Patch: three optional texture identifiers and an optional slim flag.
pub(crate) fn read_player_skin_patch(r: &mut Reader<'_>) -> Result<()> {
    for _ in 0..3 {
        if r.read_bool()? { let _texture = r.read_utf(32767)?; }
    }
    if r.read_bool()? { let _slim = r.read_bool()?; }
    Ok(())
}

/// Particle.STREAM_CODEC (EntityDataSerializers 16/17): VarInt particle type id plus
/// type-specific payload. `depth` limits nested item particles.
pub(crate) fn read_particle(r: &mut Reader<'_>, depth: u32) -> Result<()> {
    if depth > 8 {
        return Err(Error::Protocol("particle nesting too deep".into()));
    }
    let id = r.read_varint()?;
    let name = crate::builtin::particle_type_name(id as u32)
        .ok_or_else(|| Error::Protocol(format!("unknown particle type {id}")))?;
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    match name {
        "block" | "block_marker" | "falling_dust" | "dust_pillar" | "block_crumble" => {
            let _state = r.read_varint()?;
        }
        "geyser" | "geyser_plume" | "current_down" | "bubble_column_up" => {
            let _water = r.read_i32()?;
        }
        "geyser_base" | "geyser_poof" => {
            let _water = r.read_i32()?;
            let _impulse = r.read_f32()?;
        }
        "dragon_breath" => { let _power = r.read_f32()?; }
        "dust" => {
            let _color = r.read_i32()?;
            let _scale = r.read_f32()?;
        }
        "dust_color_transition" => {
            let _from = r.read_i32()?;
            let _to = r.read_i32()?;
            let _scale = r.read_f32()?;
        }
        "effect" | "instant_effect" => {
            let _color = r.read_i32()?;
            let _power = r.read_f32()?;
        }
        "entity_effect" | "tinted_leaves" | "flash" => { let _color = r.read_i32()?; }
        "sculk_charge" => { let _roll = r.read_f32()?; }
        "item" => { read_stack_template(r, depth + 1)?; }
        "vibration" => {
            let source = r.read_varint()?;
            match source {
                0 => { let _pos = r.read_i64()?; }
                1 => {
                    let _entity = r.read_varint()?;
                    let _offset = r.read_f32()?;
                }
                _ => return Err(Error::Protocol(format!("unknown position source {source}"))),
            }
            let _arrival = r.read_varint()?;
        }
        "trail" => {
            let _x = r.read_f64()?;
            let _y = r.read_f64()?;
            let _z = r.read_f64()?;
            let _color = r.read_i32()?;
            let _duration = r.read_varint()?;
        }
        "shriek" => { let _delay = r.read_varint()?; }
        _ => {}
    }
    Ok(())
}

fn read_block_predicate(r: &mut Reader<'_>, stack: &mut ItemStack, depth: u32) -> Result<()> {
    if r.read_bool()? { read_holder_set(r)?; }
    if r.read_bool()? {
        // StatePropertiesPredicate: list<PropertyMatcher>.
        for _ in 0..read_count(r)? {
            let _name = r.read_utf(32767)?;
            if r.read_bool()? {
                let _exact = r.read_utf(32767)?;
            } else {
                if r.read_bool()? { let _min = r.read_utf(32767)?; }
                if r.read_bool()? { let _max = r.read_utf(32767)?; }
            }
        }
    }
    if r.read_bool()? { let _nbt = read_nbt(r)?; }
    // DataComponentMatchers: exact predicate is a list of typed components.
    for _ in 0..read_count(r)? {
        let ty = r.read_varint()?;
        read_component_value(r, ty, stack, depth + 1)?;
    }
    // The partial component predicate has per-type codecs we do not implement;
    // refuse the packet instead of mis-reading the remainder.
    let partial = read_count(r)?;
    if partial > 0 {
        return Err(Error::Protocol(format!("unsupported component predicate count {partial}")));
    }
    Ok(())
}

fn read_adventure_predicate(r: &mut Reader<'_>, stack: &mut ItemStack, depth: u32) -> Result<()> {
    if depth > 4 { return Err(Error::Protocol("item component nesting too deep".into())); }
    for _ in 0..read_count(r)? { read_block_predicate(r, stack, depth)?; }
    Ok(())
}

fn read_sign_text(r: &mut Reader<'_>) -> Result<()> {
    for _ in 0..4 { let _ = read_component(r)?; }
    if r.read_bool()? {
        for _ in 0..4 { let _ = read_component(r)?; }
    }
    let _color = r.read_varint()?;
    let _glowing = r.read_bool()?;
    Ok(())
}

fn read_component_value(r: &mut Reader<'_>, type_id: i32, stack: &mut ItemStack, depth: u32) -> Result<()> {
    match type_id {
        // Unit components carry no payload.
        4 | 20 | 34 | 121 => {}
        // Single VarInt scalars: max_stack_size, max_damage, damage, damage_type holder,
        // rarity, repair_cost, enchantable, additional_trade_cost, block_transformer,
        // villager_food, dye, map_id, map_post_processing, ominous_bottle_amplifier,
        // base_color and all the mob-variant holders (89..118 except painting 110).
        1 | 2 | 3 | 8 | 12 | 19 | 31 | 42 | 43 | 44 | 47 | 49 | 51 | 66 | 76
        | 89 | 90 | 91 | 92 | 93 | 94 | 95 | 96 | 97 | 98 | 99 | 100 | 101 | 102
        | 103 | 104 | 105 | 106 | 107 | 108 | 109 | 111 | 112 | 113 | 114 | 115
        | 116 | 117 | 118 | 122 => {
            let v = r.read_varint()?;
            match type_id {
                2 => stack.max_damage = Some(v),
                3 => stack.damage = Some(v),
                49 => stack.map_id = Some(v),
                51 => stack.map_post_processing = Some(v),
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
        // can_place_on / can_break: AdventureModePredicate = list<BlockPredicate>
        14 | 15 => read_adventure_predicate(r, stack, depth)?,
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
        // use_effects: canSprint, interactVibrations, speedMultiplier
        5 => {
            let _sprint = r.read_bool()?;
            let _vibrations = r.read_bool()?;
            let _speed = r.read_f32()?;
        }
        // food: nutrition, saturation, canAlwaysEat
        23 => {
            let _nutrition = r.read_varint()?;
            let _saturation = r.read_f32()?;
            let _always = r.read_bool()?;
        }
        // consumable: seconds, animation, animate sound, particles, consume effects
        24 => {
            let _seconds = r.read_f32()?;
            let _animation = r.read_varint()?;
            read_optional_sound(r)?;
            let _particles = r.read_bool()?;
            for _ in 0..read_count(r)? { read_consume_effect(r, depth)?; }
        }
        // use_remainder: a single ItemStackTemplate
        25 => read_stack_template(r, depth)?,
        // use_cooldown: seconds, optional cooldown group Identifier
        26 => {
            let _seconds = r.read_f32()?;
            if r.read_bool()? { let _group = r.read_utf(32767)?; }
        }
        // damage_resistant / repairable: HolderSet
        27 | 33 => read_holder_set(r)?,
        // tool: rules, default mining speed, damage per block, creative override
        28 => {
            for _ in 0..read_count(r)? {
                read_holder_set(r)?;
                if r.read_bool()? { let _speed = r.read_f32()?; }
                if r.read_bool()? { let _correct = r.read_bool()?; }
            }
            let _speed = r.read_f32()?;
            let _damage = r.read_varint()?;
            let _creative = r.read_bool()?;
        }
        // weapon: item damage per attack, disable blocking seconds
        29 => {
            let _damage = r.read_varint()?;
            let _disable = r.read_f32()?;
        }
        // attack_range: six floats
        30 => { for _ in 0..6 { let _ = r.read_f32()?; } }
        // equippable: slot, optional equip sound, asset id, overlay, allowed entities,
        // five flags, optional shearing sound
        32 => {
            let _slot = r.read_varint()?;
            read_optional_sound(r)?;
            if r.read_bool()? { let _asset = r.read_utf(32767)?; }
            if r.read_bool()? { let _overlay = r.read_utf(32767)?; }
            if r.read_bool()? { read_holder_set(r)?; }
            for _ in 0..5 { let _ = r.read_bool()?; }
            read_optional_sound(r)?;
        }
        // death_protection: list<ConsumeEffect>
        36 => { for _ in 0..read_count(r)? { read_consume_effect(r, depth)?; } }
        // blocks_attacks: delay, scale, reductions, damage function, bypassed types, sounds
        37 => {
            let _delay = r.read_f32()?;
            let _scale = r.read_f32()?;
            for _ in 0..read_count(r)? {
                let _angle = r.read_f32()?;
                if r.read_bool()? { read_holder_set(r)?; }
                let _base = r.read_f32()?;
                let _factor = r.read_f32()?;
            }
            let _threshold = r.read_f32()?;
            let _base_damage = r.read_f32()?;
            let _factor = r.read_f32()?;
            if r.read_bool()? { read_holder_set(r)?; }
            read_optional_sound(r)?;
            read_optional_sound(r)?;
        }
        // piercing_weapon: deals knockback, dismounts, block sound, hit sound
        38 => {
            let _knockback = r.read_bool()?;
            let _dismount = r.read_bool()?;
            read_optional_sound(r)?;
            read_optional_sound(r)?;
        }
        // kinetic_weapon: cooldown, delay, three optional conditions, movement, damage, sounds
        39 => {
            let _cooldown = r.read_varint()?;
            let _delay = r.read_varint()?;
            for _ in 0..3 {
                if r.read_bool()? {
                    let _max_ticks = r.read_varint()?;
                    let _min_speed = r.read_f32()?;
                    let _min_relative = r.read_f32()?;
                }
            }
            let _forward = r.read_f32()?;
            let _multiplier = r.read_f32()?;
            read_optional_sound(r)?;
            read_optional_sound(r)?;
        }
        // attack_animation / interact_animation: SwingAnimation(type, duration)
        40 | 41 => {
            let _kind = r.read_varint()?;
            let _duration = r.read_varint()?;
        }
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
        // suspicious_stew_effects: list<(effect holder, duration)>
        56 => {
            for _ in 0..read_count(r)? {
                let _effect = r.read_varint()?;
                let _duration = r.read_varint()?;
            }
        }
        // writable_book_content: list<Filterable<String>>
        57 => {
            for _ in 0..read_count(r)? {
                let _page = r.read_utf(1024)?;
                if r.read_bool()? { let _filtered = r.read_utf(1024)?; }
            }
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
        // trim: ArmorTrim (material holder, pattern holder)
        59 => {
            read_trim_material_holder(r)?;
            read_trim_pattern_holder(r)?;
        }
        // entity_data / block_entity_data: registry id + NBT compound
        61 | 63 => {
            let _kind = r.read_varint()?;
            let _nbt = read_nbt(r)?;
        }
        // bucket_entity_data: NBT compound only
        62 => { let _nbt = read_nbt(r)?; }
        64 => read_instrument_holder(r)?,
        65 => read_trim_material_holder(r)?,
        67 => read_jukebox_holder(r)?,
        // provides_banner_patterns: HolderSet<BannerPattern> (0 + tag identifier, or n-1 ids)
        68 => { stack.banner_pattern_provider = Some(crate::recipe::decode_item_holder_set(r)?); },
        // lodestone_tracker: optional GlobalPos, tracked flag
        70 => {
            if r.read_bool()? {
                let _dimension = r.read_utf(32767)?;
                let _pos = r.read_i64()?;
            }
            let _tracked = r.read_bool()?;
        }
        // firework_explosion / fireworks
        71 => stack.firework_explosion = Some(read_firework_explosion(r)?),
        72 => {
            let flight_duration = r.read_varint()?;
            let count = read_count(r)?;
            let mut explosions = Vec::with_capacity(count as usize);
            for _ in 0..count { explosions.push(read_firework_explosion(r)?); }
            stack.fireworks = Some(crate::drops::LocalFireworks { flight_duration, explosions });
        }
        // profile: ResolvableProfile + PlayerSkin.Patch
        73 => {
            read_resolvable_profile(r)?;
            read_player_skin_patch(r)?;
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
        // pot_decorations: four optional ItemStackTemplates (back, left, right, front)
        77 => {
            for _ in 0..4 {
                if r.read_bool()? { read_stack_template(r, depth)?; }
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
        // bees: list<Occupant> (entity type + entity NBT + ticks in hive + min ticks)
        80 => {
            for _ in 0..read_count(r)? {
                let _kind = r.read_varint()?;
                let _nbt = read_nbt(r)?;
                let _ticks = r.read_varint()?;
                let _min_ticks = r.read_varint()?;
            }
        }
        // sulfur_cube_content: a single ItemStackTemplate
        81 => read_stack_template(r, depth)?,
        // break_sound: Holder<SoundEvent>
        84 => read_sound_holder(r)?,
        // compostable: ResolvableInt
        85 => read_resolvable_int(r)?,
        // cooking_fuel / brewing_fuel: ResolvableInt + ResolvableFloat
        86 | 87 => {
            read_resolvable_int(r)?;
            read_resolvable_float(r)?;
        }
        // mob_visibility: HolderSet<EntityType> + float range
        88 => {
            read_holder_set(r)?;
            let _range = r.read_f32()?;
        }
        // painting/variant: Holder<PaintingVariant>
        110 => read_painting_holder(r)?,
        // sign_text_front / sign_text_back: SignText
        119 | 120 => read_sign_text(r)?,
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

    fn stack_with(id: i32, payload: &dyn Fn(&mut Writer)) {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0); w.varint(id);
        payload(&mut w);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap_or_else(|e| panic!("component {id}: {e}"));
        assert_eq!(s.count, 1);
        assert_eq!(r.remaining(), 0, "component {id} left bytes");
    }

    fn component_nbt(w: &mut Writer, text: &str) {
        w.u8(10);
        w.u8(8); w.u16(4); w.bytes(b"text");
        w.u16(text.len() as u16); w.bytes(text.as_bytes());
        w.u8(0);
    }

    #[test]
    fn map_id_component_is_stored_on_stack() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(49); w.varint(42);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.map_id, Some(42));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn banner_pattern_provider_component_is_stored_on_stack() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(68); w.varint(3); w.varint(4); w.varint(5);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.banner_pattern_provider, Some(crate::recipe::ItemHolderSet::Ids(vec![4, 5])));
        assert_eq!(r.remaining(), 0);

        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(68); w.varint(0); w.utf("xycl:patterns");
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.banner_pattern_provider, Some(crate::recipe::ItemHolderSet::Tag("xycl:patterns".to_string())));
        assert_eq!(r.remaining(), 0);

        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(68); w.varint(1);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.banner_pattern_provider, Some(crate::recipe::ItemHolderSet::Ids(vec![])));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn firework_components_are_stored_on_stack() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(2); w.varint(0);
        w.varint(71); w.varint(2);
        w.varint(2); w.i32(0x112233); w.i32(0x445566);
        w.varint(1); w.i32(0x778899);
        w.bool(true); w.bool(false);
        w.varint(72); w.varint(2);
        w.varint(1);
        w.varint(3); w.varint(1); w.i32(0xAABBCC); w.varint(0); w.bool(false); w.bool(true);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.firework_explosion, Some(crate::drops::LocalFireworkExplosion {
            shape: 2,
            colors: vec![0x112233, 0x445566],
            fade_colors: vec![0x778899],
            has_trail: true,
            has_twinkle: false,
        }));
        assert_eq!(s.fireworks, Some(crate::drops::LocalFireworks {
            flight_duration: 2,
            explosions: vec![crate::drops::LocalFireworkExplosion {
                shape: 3,
                colors: vec![0xAABBCC],
                fade_colors: vec![],
                has_trail: false,
                has_twinkle: true,
            }],
        }));
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn custom_name_component_is_decoded() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(6);
        component_nbt(&mut w, "Sword");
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
        w.varint(11); w.varint(1); component_nbt(&mut w, "Lore");
        w.varint(13); w.varint(1); w.varint(3); w.varint(2);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let _ = read_item_stack(&mut r).unwrap();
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
        w.varint(1); w.varint(1); w.varint(1); w.varint(0); w.varint(200);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let err = read_item_stack(&mut r).unwrap_err().to_string();
        assert!(err.contains("unsupported item component 200"), "{err}");
    }

    #[test]
    fn banner_patterns_component_decodes() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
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
        w.varint(78); w.varint(2);
        w.bool(true); w.varint(1); w.varint(3); w.varint(0); w.varint(0);
        w.bool(false);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let s = read_item_stack(&mut r).unwrap();
        assert_eq!(s.item_id, 1);
        assert_eq!(r.remaining(), 0);
    }

    #[test]
    fn use_effects_food_and_consumable_components_decode() {
        stack_with(5, &|w| { w.bool(true); w.bool(false); w.f32(1.2); });
        stack_with(23, &|w| { w.varint(4); w.f32(0.3); w.bool(true); });
        // consumable: seconds, animation, direct sound holder, particles, one ClearAllEffects
        stack_with(24, &|w| {
            w.f32(1.6); w.varint(0);
            w.bool(true); w.varint(0); w.utf("minecraft:entity.generic.burp"); w.bool(false);
            w.bool(true); w.varint(1); w.varint(2);
        });
        // consumable with ApplyStatusEffects(0) consuming one effect instance
        stack_with(24, &|w| {
            w.f32(0.8); w.varint(1); w.bool(false); w.bool(false);
            w.varint(1); w.varint(0); w.varint(1); w.varint(0); w.varint(0); w.varint(20);
            w.bool(false); w.bool(true); w.bool(true); w.bool(false);
            w.f32(0.5);
        });
        stack_with(26, &|w| { w.f32(0.5); w.bool(true); w.utf("minecraft:ender_pearl"); });
    }

    #[test]
    fn tool_weapon_and_equippable_components_decode() {
        // tool: one rule (holder set tag), speed, correct flag; then defaults
        stack_with(28, &|w| {
            w.varint(1); w.varint(0); w.utf("minecraft:mineable/pickaxe");
            w.bool(true); w.f32(8.0); w.bool(true); w.bool(true);
            w.f32(1.0); w.varint(1); w.bool(false);
        });
        stack_with(29, &|w| { w.varint(3); w.f32(0.5); });
        stack_with(30, &|w| { for _ in 0..6 { w.f32(3.0); } });
        // equippable: slot, no sounds, asset, no overlay, no entity set, 5 flags, no shear sound
        stack_with(32, &|w| {
            w.varint(1); w.bool(false); w.bool(true); w.utf("minecraft:iron");
            w.bool(false); w.bool(false);
            for _ in 0..5 { w.bool(true); }
            w.bool(false);
        });
        // repairable: HolderSet with one registry holder (wire count n=2 means 1 holder)
        stack_with(33, &|w| { w.varint(2); w.varint(5); });
    }

    #[test]
    fn defense_and_animation_components_decode() {
        stack_with(27, &|w| { w.varint(0); w.utf("minecraft:is_fall"); });
        stack_with(36, &|w| { w.varint(1); w.varint(2); });
        // blocks_attacks: delay, scale, one reduction (no entity set), damage function,
        // no bypassed types, no block sound, one disable sound
        stack_with(37, &|w| {
            w.f32(0.0); w.f32(1.0);
            w.varint(1); w.f32(90.0); w.bool(false); w.f32(0.0); w.f32(1.0);
            w.f32(0.0); w.f32(0.0); w.f32(1.0);
            w.bool(false); w.bool(false);
            w.bool(true); w.varint(2);
        });
        stack_with(38, &|w| { w.bool(true); w.bool(true); w.bool(false); w.bool(false); });
        stack_with(39, &|w| {
            w.varint(10); w.varint(0);
            w.bool(true); w.varint(1); w.f32(1.0); w.f32(2.0);
            w.bool(true); w.varint(1); w.f32(1.0); w.f32(2.0);
            w.bool(false); w.f32(1.0); w.f32(1.0); w.bool(false); w.bool(false);
        });
        stack_with(40, &|w| { w.varint(1); w.varint(20); });
        stack_with(41, &|w| { w.varint(0); w.varint(10); });
    }

    #[test]
    fn decorative_and_book_components_decode() {
        stack_with(17, &|w| { w.varint(1); w.f32(1.0); w.varint(0); w.varint(0); w.varint(0); });
        stack_with(56, &|w| { w.varint(1); w.varint(1); w.varint(200); });
        stack_with(57, &|w| { w.varint(1); w.utf("hello"); w.bool(false); });
        stack_with(58, &|w| {
            w.utf("Title"); w.bool(false); w.utf("Author"); w.varint(0);
            w.varint(1); component_nbt(w, "Page"); w.bool(false); w.bool(true);
        });
        stack_with(75, &|w| {
            w.varint(2);
            w.varint(7); w.varint(14);
            w.varint(0); w.utf("creeper"); w.utf("block.minecraft.banner.creeper"); w.varint(15);
        });
    }

    #[test]
    fn holder_components_decode() {
        // trim: inline material + inline pattern
        stack_with(59, &|w| {
            w.varint(0); w.utf("minecraft:gold"); component_nbt(w, "Gold");
            w.varint(0); w.utf("minecraft:silence"); component_nbt(w, "Silence");
            w.bool(false);
        });
        // instrument: inline sound (direct identifier), floats, varint, description
        stack_with(64, &|w| {
            w.varint(0); w.varint(0); w.utf("minecraft:item.goat_horn.sound.0"); w.bool(false);
            w.f32(7.0); w.f32(256.0); w.varint(1); component_nbt(w, "Ponder");
        });
        stack_with(65, &|w| { w.varint(1); });
        // jukebox: inline sound and description
        stack_with(67, &|w| {
            w.varint(0); w.varint(0); w.utf("minecraft:music_disc.13"); w.bool(false);
            component_nbt(w, "13"); w.f32(178.0); w.varint(15);
        });
        stack_with(68, &|w| { w.varint(0); w.utf("minecraft:pattern_item/flower"); });
        stack_with(84, &|w| { w.varint(0); w.utf("minecraft:item.shield.block"); w.bool(true); w.f32(8.0); });
    }

    #[test]
    fn map_lodestone_profile_and_sign_components_decode() {
        stack_with(49, &|w| { w.varint(42); });
        stack_with(70, &|w| { w.bool(true); w.utf("minecraft:overworld"); w.i64(12345); w.bool(true); });
        stack_with(71, &|w| {
            w.varint(1); w.varint(1); w.i32(0xFF0000); w.varint(0); w.bool(true); w.bool(false);
        });
        stack_with(72, &|w| {
            w.varint(1); // flight duration
            w.varint(1); // one explosion
            w.varint(1); w.varint(1); w.i32(0x00FF00); w.varint(0); w.bool(false); w.bool(true);
        });
        stack_with(73, &|w| {
            w.bool(true);
            for i in 0..16u8 { w.u8(i); }
            w.utf("Steve");
            w.varint(1); w.utf("textures"); w.utf("abc");
            w.bool(false); w.bool(false); w.bool(false); w.bool(false); w.bool(false);
        });
        stack_with(73, &|w| {
            w.bool(false); w.bool(true); w.utf("Alex"); w.bool(false);
            w.varint(0);
            w.bool(true); w.utf("minecraft:entity/player/wide/alex");
            w.bool(false); w.bool(false); w.bool(true); w.bool(true);
        });
        stack_with(119, &|w| {
            for i in 0..4 { component_nbt(w, &format!("L{i}")); }
            w.bool(false); w.varint(1); w.bool(true);
        });
        stack_with(120, &|w| {
            for i in 0..4 { component_nbt(w, &format!("L{i}")); }
            w.bool(true);
            for i in 0..4 { component_nbt(w, &format!("F{i}")); }
            w.varint(0); w.bool(false);
        });
    }

    #[test]
    fn container_and_entity_components_decode() {
        stack_with(61, &|w| {
            w.varint(54); w.u8(10); w.u8(8); w.u16(2); w.bytes(b"id"); w.u16(6); w.bytes(b"zombie"); w.u8(0);
        });
        stack_with(62, &|w| { w.u8(10); w.u8(8); w.u16(1); w.bytes(b"x"); w.u16(1); w.bytes(b"1"); w.u8(0); });
        stack_with(63, &|w| { w.varint(3); w.u8(10); w.u8(0); });
        // pot_decorations: four optional templates, two present
        stack_with(77, &|w| {
            w.bool(true); w.varint(1); w.varint(1); w.varint(0); w.varint(0);
            w.bool(false); w.bool(false);
            w.bool(true); w.varint(2); w.varint(1); w.varint(0); w.varint(0);
        });
        stack_with(79, &|w| { w.varint(1); w.utf("facing"); w.utf("north"); });
        // bees: one occupant
        stack_with(80, &|w| {
            w.varint(1); w.varint(3); w.u8(10); w.u8(0); w.varint(5); w.varint(600);
        });
        stack_with(81, &|w| { w.varint(1); w.varint(2); w.varint(0); w.varint(0); });
        stack_with(85, &|w| { w.bool(true); w.i32(30); });
        stack_with(86, &|w| { w.bool(true); w.i32(2); w.bool(true); w.f32(1.5); });
        stack_with(87, &|w| { w.bool(false); w.utf("minecraft:blaze"); w.bool(true); w.f32(2.0); });
        stack_with(88, &|w| { w.varint(0); w.utf("minecraft:skeleton"); w.f32(10.0); });
        // painting: inline variant (width, height, asset, optional title, optional author)
        stack_with(110, &|w| {
            w.varint(0); w.varint(2); w.varint(2); w.utf("minecraft:kebab");
            w.bool(true); component_nbt(w, "Kebab"); w.bool(false);
        });
        stack_with(92, &|w| { w.varint(1); });
        stack_with(118, &|w| { w.varint(0); });
        stack_with(122, &|w| { w.varint(3); });
    }

    #[test]
    fn adventure_predicate_components_decode() {
        // can_place_on: one predicate with block tag choice, state matcher, no nbt, exact components
        stack_with(14, &|w| {
            w.varint(1);
            w.bool(true); w.varint(0); w.utf("minecraft:stone");
            w.bool(true); w.varint(1); w.utf("facing"); w.bool(true); w.utf("north");
            w.bool(false);
            w.varint(1); w.varint(2); w.varint(100);
            w.varint(0);
        });
        // can_break: empty predicate list
        stack_with(15, &|w| { w.varint(0); });
    }

    #[test]
    fn partial_component_predicate_is_rejected() {
        let mut w = Writer::new();
        w.varint(1); w.varint(1); w.varint(1); w.varint(0);
        w.varint(14); w.varint(1);
        w.bool(false); w.bool(false); w.bool(false); w.varint(0); w.varint(1);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let err = read_item_stack(&mut r).unwrap_err().to_string();
        assert!(err.contains("component predicate"), "{err}");
    }
}
