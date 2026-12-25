//! ClientboundCommandsPacket (26.4): the server's command tree (Brigadier-style nodes),
//! including the payloads of all serializable argument types and custom suggestion sources.
use crate::error::{Error, Result};
use crate::io::Reader;
use crate::nbt::read_component;

const MAX_NODES: i32 = 65536;
const MAX_CHILDREN: i32 = 65536;
const MAX_SUGGESTIONS: i32 = 65536;

const TYPE_MASK: u8 = 3;
const FLAG_EXECUTABLE: u8 = 4;
const FLAG_REDIRECT: u8 = 8;
const FLAG_CUSTOM_SUGGESTIONS: u8 = 16;
const FLAG_RESTRICTED: u8 = 32;

/// Registry ids of the serializable command argument types in 26.4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArgumentType {
    Angle,
    BlockPos,
    BlockPredicate,
    BlockState,
    Bool,
    ColumnPos,
    Component,
    ContextFloatProvider,
    ContextIntProvider,
    Dialog,
    Dimension,
    Double,
    Entity,
    EntityAnchor,
    Feature,
    Float,
    FloatRange,
    Function,
    GameProfile,
    Gamemode,
    GreedyString,
    Heightmap,
    HexColor,
    IntRange,
    Integer,
    ItemPredicate,
    ItemSlot,
    ItemSlots,
    ItemStack,
    Long,
    LootModifier,
    LootPredicate,
    LootTable,
    Message,
    NbtCompoundTag,
    NbtPath,
    NbtTag,
    Objective,
    ObjectiveCriteria,
    Operation,
    Particle,
    Pattern,
    QuotedString,
    Resource,
    ResourceLocation,
    ResourceOrTag,
    ResourceSelector,
    Rotation,
    ScoreHolder,
    ScoreboardSlot,
    SlotSource,
    Style,
    SwingAnimation,
    Swizzle,
    Team,
    TeamColor,
    TemplateMirror,
    TemplateRotation,
    Time,
    Uuid,
    Vec2,
    Vec3,
    Word,
}

impl ArgumentType {
    /// Map a COMMAND_ARGUMENT_TYPE registry id to its argument type.
    pub fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            0 => Self::Angle,
            1 => Self::BlockPos,
            2 => Self::BlockPredicate,
            3 => Self::BlockState,
            4 => Self::Bool,
            5 => Self::ColumnPos,
            6 => Self::Component,
            7 => Self::ContextFloatProvider,
            8 => Self::ContextIntProvider,
            9 => Self::Dialog,
            10 => Self::Dimension,
            11 => Self::Double,
            12 => Self::Entity,
            13 => Self::EntityAnchor,
            14 => Self::Feature,
            15 => Self::Float,
            16 => Self::FloatRange,
            17 => Self::Function,
            18 => Self::GameProfile,
            19 => Self::Gamemode,
            20 => Self::GreedyString,
            21 => Self::Heightmap,
            22 => Self::HexColor,
            23 => Self::IntRange,
            24 => Self::Integer,
            25 => Self::ItemPredicate,
            26 => Self::ItemSlot,
            27 => Self::ItemSlots,
            28 => Self::ItemStack,
            29 => Self::Long,
            30 => Self::LootModifier,
            31 => Self::LootPredicate,
            32 => Self::LootTable,
            33 => Self::Message,
            34 => Self::NbtCompoundTag,
            35 => Self::NbtPath,
            36 => Self::NbtTag,
            37 => Self::Objective,
            38 => Self::ObjectiveCriteria,
            39 => Self::Operation,
            40 => Self::Particle,
            41 => Self::Pattern,
            42 => Self::QuotedString,
            43 => Self::Resource,
            44 => Self::ResourceLocation,
            45 => Self::ResourceOrTag,
            46 => Self::ResourceSelector,
            47 => Self::Rotation,
            48 => Self::ScoreHolder,
            49 => Self::ScoreboardSlot,
            50 => Self::SlotSource,
            51 => Self::Style,
            52 => Self::SwingAnimation,
            53 => Self::Swizzle,
            54 => Self::Team,
            55 => Self::TeamColor,
            56 => Self::TemplateMirror,
            57 => Self::TemplateRotation,
            58 => Self::Time,
            59 => Self::Uuid,
            60 => Self::Vec2,
            61 => Self::Vec3,
            62 => Self::Word,
            _ => return None,
        })
    }

    /// Registry key name of this argument type.
    pub fn name(self) -> &'static str {
        match self {
            Self::Angle => "angle",
            Self::BlockPos => "block_pos",
            Self::BlockPredicate => "block_predicate",
            Self::BlockState => "block_state",
            Self::Bool => "bool",
            Self::ColumnPos => "column_pos",
            Self::Component => "component",
            Self::ContextFloatProvider => "context_float_provider",
            Self::ContextIntProvider => "context_int_provider",
            Self::Dialog => "dialog",
            Self::Dimension => "dimension",
            Self::Double => "double",
            Self::Entity => "entity",
            Self::EntityAnchor => "entity_anchor",
            Self::Feature => "feature",
            Self::Float => "float",
            Self::FloatRange => "float_range",
            Self::Function => "function",
            Self::GameProfile => "game_profile",
            Self::Gamemode => "gamemode",
            Self::GreedyString => "greedy_string",
            Self::Heightmap => "heightmap",
            Self::HexColor => "hex_color",
            Self::IntRange => "int_range",
            Self::Integer => "integer",
            Self::ItemPredicate => "item_predicate",
            Self::ItemSlot => "item_slot",
            Self::ItemSlots => "item_slots",
            Self::ItemStack => "item_stack",
            Self::Long => "long",
            Self::LootModifier => "loot_modifier",
            Self::LootPredicate => "loot_predicate",
            Self::LootTable => "loot_table",
            Self::Message => "message",
            Self::NbtCompoundTag => "nbt_compound_tag",
            Self::NbtPath => "nbt_path",
            Self::NbtTag => "nbt_tag",
            Self::Objective => "objective",
            Self::ObjectiveCriteria => "objective_criteria",
            Self::Operation => "operation",
            Self::Particle => "particle",
            Self::Pattern => "pattern",
            Self::QuotedString => "quoted_string",
            Self::Resource => "resource",
            Self::ResourceLocation => "resource_location",
            Self::ResourceOrTag => "resource_or_tag",
            Self::ResourceSelector => "resource_selector",
            Self::Rotation => "rotation",
            Self::ScoreHolder => "score_holder",
            Self::ScoreboardSlot => "scoreboard_slot",
            Self::SlotSource => "slot_source",
            Self::Style => "style",
            Self::SwingAnimation => "swing_animation",
            Self::Swizzle => "swizzle",
            Self::Team => "team",
            Self::TeamColor => "team_color",
            Self::TemplateMirror => "template_mirror",
            Self::TemplateRotation => "template_rotation",
            Self::Time => "time",
            Self::Uuid => "uuid",
            Self::Vec2 => "vec2",
            Self::Vec3 => "vec3",
            Self::Word => "word",
        }
    }
}

/// Payload carried by an argument node in addition to its name and type.
#[derive(Clone, Debug, PartialEq)]
pub enum ArgumentValue {
    /// Argument types whose stream codec carries no data.
    None,
    /// Single boolean payload: score_holder.multiple, vec2/vec3.auto_center.
    Bool(bool),
    /// entity argument: single_result and players_only flags.
    EntityFlags { single_result: bool, players_only: bool },
    /// Inclusive/exclusive bounds (MinMaxBounds.Bounds) for integer/time.
    BoundsInt { min: Option<i32>, max: Option<i32> },
    /// Bounds for long arguments.
    BoundsLong { min: Option<i64>, max: Option<i64> },
    /// Bounds for float arguments.
    BoundsFloat { min: Option<f32>, max: Option<f32> },
    /// Bounds for double arguments.
    BoundsDouble { min: Option<f64>, max: Option<f64> },
    /// Loot context key set registry id (context providers, loot_*, slot_source).
    ContextKeySet(i32),
    /// Registry key identifier for resource/resource_or_tag/resource_selector arguments.
    ResourceRegistry(String),
    /// Regex argument with an optional error message component.
    Pattern { pattern: String, error_message: Option<String> },
}

/// Custom suggestion source attached to an argument node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomSuggestion {
    AskServer,
    AvailableSounds,
    SummonableEntities,
    PostEffects,
    Literal(Vec<String>),
}

/// Argument node details.
#[derive(Clone, Debug, PartialEq)]
pub struct ArgumentNode {
    pub name: String,
    pub argument_type: ArgumentType,
    pub value: ArgumentValue,
    /// Present when the node requests custom suggestions from the client.
    pub suggestions: Option<CustomSuggestion>,
}

/// Kind of a command tree node.
#[derive(Clone, Debug, PartialEq)]
pub enum CommandNodeKind {
    Root,
    Literal(String),
    Argument(ArgumentNode),
}

/// One node of the server command tree. Indices in `children` and `redirect` refer to
/// positions in [`CommandTree::nodes`].
#[derive(Clone, Debug, PartialEq)]
pub struct CommandNode {
    /// Raw flags byte (type in low two bits, executable/redirect/restricted in high bits).
    pub flags: u8,
    pub children: Vec<i32>,
    pub redirect: Option<i32>,
    pub kind: CommandNodeKind,
}

impl CommandNode {
    pub fn is_executable(&self) -> bool { self.flags & FLAG_EXECUTABLE != 0 }
    pub fn is_restricted(&self) -> bool { self.flags & FLAG_RESTRICTED != 0 }
    pub fn has_custom_suggestions(&self) -> bool { self.flags & FLAG_CUSTOM_SUGGESTIONS != 0 }
}

/// Decoded command tree.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandTree {
    pub nodes: Vec<CommandNode>,
    /// Index of the root node (normally 0).
    pub root: i32,
}

impl CommandTree {
    /// Root node, if `root` is valid (it always is for decoded trees).
    pub fn root_node(&self) -> Option<&CommandNode> { self.nodes.get(self.root as usize) }
}

fn read_bounds_i32(r: &mut Reader<'_>) -> Result<ArgumentValue> {
    let flags = r.read_u8()?;
    let min = if flags & 1 != 0 { Some(r.read_i32()?) } else { None };
    let max = if flags & 2 != 0 { Some(r.read_i32()?) } else { None };
    Ok(ArgumentValue::BoundsInt { min, max })
}

fn read_bounds_i64(r: &mut Reader<'_>) -> Result<ArgumentValue> {
    let flags = r.read_u8()?;
    let min = if flags & 1 != 0 { Some(r.read_i64()?) } else { None };
    let max = if flags & 2 != 0 { Some(r.read_i64()?) } else { None };
    Ok(ArgumentValue::BoundsLong { min, max })
}

fn read_bounds_f32(r: &mut Reader<'_>) -> Result<ArgumentValue> {
    let flags = r.read_u8()?;
    let min = if flags & 1 != 0 { Some(r.read_f32()?) } else { None };
    let max = if flags & 2 != 0 { Some(r.read_f32()?) } else { None };
    Ok(ArgumentValue::BoundsFloat { min, max })
}

fn read_bounds_f64(r: &mut Reader<'_>) -> Result<ArgumentValue> {
    let flags = r.read_u8()?;
    let min = if flags & 1 != 0 { Some(r.read_f64()?) } else { None };
    let max = if flags & 2 != 0 { Some(r.read_f64()?) } else { None };
    Ok(ArgumentValue::BoundsDouble { min, max })
}

/// Read the per-type payload selected by `SerializableArgumentTypes.STREAM_CODEC`.
fn read_argument_value(r: &mut Reader<'_>, arg_type: ArgumentType) -> Result<ArgumentValue> {
    use ArgumentType::*;
    Ok(match arg_type {
        Integer | Time => read_bounds_i32(r)?,
        Long => read_bounds_i64(r)?,
        Float => read_bounds_f32(r)?,
        Double => read_bounds_f64(r)?,
        Entity => {
            let flags = r.read_u8()?;
            ArgumentValue::EntityFlags { single_result: flags & 1 != 0, players_only: flags & 2 != 0 }
        }
        ContextFloatProvider | ContextIntProvider | LootModifier | LootPredicate | LootTable | SlotSource => {
            ArgumentValue::ContextKeySet(r.read_varint()?)
        }
        Pattern => {
            // ByteBufCodecs.PATTERN is a UTF8 string; the error message is an optional component.
            let pattern = r.read_utf(32767)?;
            let error_message = if r.read_bool()? { Some(read_component(r)?) } else { None };
            ArgumentValue::Pattern { pattern, error_message }
        }
        Resource | ResourceOrTag | ResourceSelector => {
            ArgumentValue::ResourceRegistry(r.read_utf(32767)?)
        }
        ScoreHolder | Vec2 | Vec3 => ArgumentValue::Bool(r.read_bool()?),
        _ => ArgumentValue::None,
    })
}

fn read_custom_suggestion(r: &mut Reader<'_>) -> Result<CustomSuggestion> {
    let id = r.read_varint()?;
    Ok(match id {
        0 => CustomSuggestion::AskServer,
        1 => CustomSuggestion::AvailableSounds,
        2 => CustomSuggestion::SummonableEntities,
        3 => CustomSuggestion::PostEffects,
        4 => {
            let count = r.read_varint()?;
            if !(0..=MAX_SUGGESTIONS).contains(&count) {
                return Err(Error::Protocol(format!("bad literal suggestion count {count}")));
            }
            let mut values = Vec::with_capacity(count as usize);
            for _ in 0..count { values.push(r.read_utf(32767)?); }
            CustomSuggestion::Literal(values)
        }
        other => return Err(Error::Protocol(format!("unknown command suggestion type {other}"))),
    })
}

/// Decode ClientboundCommandsPacket: a VarInt-prefixed node list followed by the root index.
pub fn decode_commands(r: &mut Reader<'_>) -> Result<CommandTree> {
    let count = r.read_varint()?;
    if !(1..=MAX_NODES).contains(&count) {
        return Err(Error::Protocol(format!("bad command node count {count}")));
    }
    let mut nodes = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let flags = r.read_u8()?;
        let child_count = r.read_varint()?;
        if !(0..=MAX_CHILDREN).contains(&child_count) {
            return Err(Error::Protocol(format!("bad command child count {child_count}")));
        }
        let mut children = Vec::with_capacity(child_count as usize);
        for _ in 0..child_count { children.push(r.read_varint()?); }
        let redirect = if flags & FLAG_REDIRECT != 0 { Some(r.read_varint()?) } else { None };
        let kind = match flags & TYPE_MASK {
            0 => CommandNodeKind::Root,
            1 => CommandNodeKind::Literal(r.read_utf(32767)?),
            2 => {
                let name = r.read_utf(32767)?;
                let type_id = r.read_varint()?;
                let argument_type = ArgumentType::from_id(type_id)
                    .ok_or_else(|| Error::Protocol(format!("unknown command argument type {type_id}")))?;
                let value = read_argument_value(r, argument_type)?;
                let suggestions = if flags & FLAG_CUSTOM_SUGGESTIONS != 0 {
                    Some(read_custom_suggestion(r)?)
                } else {
                    None
                };
                CommandNodeKind::Argument(ArgumentNode { name, argument_type, value, suggestions })
            }
            other => return Err(Error::Protocol(format!("bad command node type {other}"))),
        };
        nodes.push(CommandNode { flags, children, redirect, kind });
    }
    let root = r.read_varint()?;
    let valid = |index: i32| (0..count).contains(&index);
    if !valid(root) {
        return Err(Error::Protocol(format!("command root index {root} out of range (0..{count})")));
    }
    for (index, node) in nodes.iter().enumerate() {
        for &child in &node.children {
            if !valid(child) {
                return Err(Error::Protocol(format!("command node {index} child {child} out of range (0..{count})")));
            }
        }
        if let Some(target) = node.redirect {
            if !valid(target) {
                return Err(Error::Protocol(format!("command node {index} redirect {target} out of range (0..{count})")));
            }
        }
    }
    Ok(CommandTree { nodes, root })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    #[test]
    fn argument_type_registry_ids_round_trip() {
        for id in 0..63 {
            let ty = ArgumentType::from_id(id).unwrap();
            assert_eq!(ArgumentType::from_id(id), Some(ty));
            assert!(!ty.name().is_empty());
        }
        assert_eq!(ArgumentType::from_id(0).unwrap().name(), "angle");
        assert_eq!(ArgumentType::from_id(12), Some(ArgumentType::Entity));
        assert_eq!(ArgumentType::from_id(41), Some(ArgumentType::Pattern));
        assert_eq!(ArgumentType::from_id(62), Some(ArgumentType::Word));
        assert_eq!(ArgumentType::from_id(-1), None);
        assert_eq!(ArgumentType::from_id(63), None);
    }

    fn push_node_trailing(children: &[i32], flags: u8) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(flags);
        w.varint(children.len() as i32);
        for &c in children { w.varint(c); }
        w.into_vec()
    }

    #[test]
    fn decode_small_command_tree() {
        let mut w = Writer::new();
        // 4 nodes: root(0) -> literal(1) "give" -> argument(2) "targets" entity -> argument(3) "count" integer(1..=64)
        w.varint(4);
        w.bytes(&push_node_trailing(&[1], 0));
        w.bytes(&push_node_trailing(&[2], 1 | FLAG_EXECUTABLE));
        w.utf("give");
        // argument node with entity type, flags type=2, executable + redirect to node 0 (tests redirect placement)
        w.bytes(&push_node_trailing(&[3], 2 | FLAG_REDIRECT | FLAG_CUSTOM_SUGGESTIONS));
        w.varint(0); // redirect target
        w.utf("targets");
        w.varint(12); // entity
        w.u8(1); // single_result
        w.varint(0); // ask_server
        // integer argument with bounds 1..=64
        w.bytes(&push_node_trailing(&[], 2));
        w.utf("count");
        w.varint(24); // integer
        w.u8(3); w.i32(1); w.i32(64);
        w.varint(0); // root index
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let tree = decode_commands(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(tree.root, 0);
        assert_eq!(tree.nodes.len(), 4);
        assert_eq!(tree.nodes[0].kind, CommandNodeKind::Root);
        assert_eq!(tree.nodes[0].children, vec![1]);
        assert_eq!(tree.nodes[1].kind, CommandNodeKind::Literal("give".into()));
        assert!(tree.nodes[1].is_executable());
        assert_eq!(tree.nodes[1].children, vec![2]);
        let arg2 = tree.nodes[2].kind.clone();
        let CommandNodeKind::Argument(arg2) = arg2 else { panic!("expected argument") };
        assert_eq!(arg2.name, "targets");
        assert_eq!(arg2.argument_type, ArgumentType::Entity);
        assert_eq!(arg2.value, ArgumentValue::EntityFlags { single_result: true, players_only: false });
        assert_eq!(arg2.suggestions, Some(CustomSuggestion::AskServer));
        assert_eq!(tree.nodes[2].redirect, Some(0));
        assert!(tree.nodes[2].has_custom_suggestions());
        let arg3 = tree.nodes[3].kind.clone();
        let CommandNodeKind::Argument(arg3) = arg3 else { panic!("expected argument") };
        assert_eq!(arg3.value, ArgumentValue::BoundsInt { min: Some(1), max: Some(64) });
        assert_eq!(arg3.suggestions, None);
    }

    #[test]
    fn decode_argument_value_payloads() {
        let decode_node = |arg_type: ArgumentType, payload: &[u8]| -> ArgumentValue {
            let mut w = Writer::new();
            w.varint(2);
            w.bytes(&push_node_trailing(&[], 2));
            w.utf("x");
            w.varint(arg_type as i32);
            w.bytes(payload);
            w.varint(0);
            // prepend root node: node count must be 1 for this minimal tree? use 2 nodes: root + arg
            let mut out = Writer::new();
            out.varint(2);
            out.bytes(&push_node_trailing(&[1], 0));
            out.bytes(&w.into_vec()[1..]);
            out.varint(0);
            let bytes = out.into_vec();
            let tree = decode_commands(&mut Reader::new(&bytes)).unwrap();
            let CommandNodeKind::Argument(arg) = &tree.nodes[1].kind else { panic!("expected argument") };
            arg.value.clone()
        };
        // double bounds with min only
        let mut b = Writer::new(); b.u8(1); b.f64(-2.5);
        assert_eq!(decode_node(ArgumentType::Double, &b.into_vec()), ArgumentValue::BoundsDouble { min: Some(-2.5), max: None });
        // long bounds with max only
        let mut b = Writer::new(); b.u8(2); b.i64(5000000000);
        assert_eq!(decode_node(ArgumentType::Long, &b.into_vec()), ArgumentValue::BoundsLong { min: None, max: Some(5000000000) });
        // float bounds both
        let mut b = Writer::new(); b.u8(3); b.f32(0.5); b.f32(2.0);
        assert_eq!(decode_node(ArgumentType::Float, &b.into_vec()), ArgumentValue::BoundsFloat { min: Some(0.5), max: Some(2.0) });
        // context key set registry id
        let mut b = Writer::new(); b.varint(5);
        assert_eq!(decode_node(ArgumentType::LootTable, &b.into_vec()), ArgumentValue::ContextKeySet(5));
        // resource registry identifier
        let mut b = Writer::new(); b.utf("minecraft:item");
        assert_eq!(decode_node(ArgumentType::Resource, &b.into_vec()), ArgumentValue::ResourceRegistry("minecraft:item".into()));
        // pattern with optional component error message (network NBT string)
        let mut b = Writer::new(); b.utf("[a-z]+"); b.bool(true); b.u8(8); b.u16(3); b.bytes(b"bad");
        assert_eq!(decode_node(ArgumentType::Pattern, &b.into_vec()), ArgumentValue::Pattern { pattern: "[a-z]+".into(), error_message: Some("bad".into()) });
        // pattern without error message
        let mut b = Writer::new(); b.utf("[a-z]+"); b.bool(false);
        assert_eq!(decode_node(ArgumentType::Pattern, &b.into_vec()), ArgumentValue::Pattern { pattern: "[a-z]+".into(), error_message: None });
        // bool payloads
        assert_eq!(decode_node(ArgumentType::Vec3, &[1]), ArgumentValue::Bool(true));
        assert_eq!(decode_node(ArgumentType::ScoreHolder, &[0]), ArgumentValue::Bool(false));
        // no payload
        assert_eq!(decode_node(ArgumentType::Angle, &[]), ArgumentValue::None);
        assert_eq!(decode_node(ArgumentType::IntRange, &[]), ArgumentValue::None);
    }

    #[test]
    fn decode_literal_custom_suggestions() {
        let mut w = Writer::new();
        w.varint(2);
        w.bytes(&push_node_trailing(&[1], 0));
        w.bytes(&push_node_trailing(&[], 2 | FLAG_CUSTOM_SUGGESTIONS));
        w.utf("mode");
        w.varint(62); // word
        w.varint(4); // literal suggestions
        w.varint(2); w.utf("on"); w.utf("off");
        w.varint(0);
        let bytes = w.into_vec();
        let tree = decode_commands(&mut Reader::new(&bytes)).unwrap();
        let CommandNodeKind::Argument(arg) = &tree.nodes[1].kind else { panic!("expected argument") };
        assert_eq!(arg.suggestions, Some(CustomSuggestion::Literal(vec!["on".into(), "off".into()])));
    }

    #[test]
    fn reject_invalid_command_packets() {
        // unknown argument type id
        let mut w = Writer::new();
        w.varint(2);
        w.bytes(&push_node_trailing(&[1], 0));
        w.bytes(&push_node_trailing(&[], 2));
        w.utf("x");
        w.varint(999);
        w.varint(0);
        assert!(decode_commands(&mut Reader::new(&w.into_vec())).is_err());
        // root index out of range
        let mut w = Writer::new();
        w.varint(1);
        w.bytes(&push_node_trailing(&[], 0));
        w.varint(5);
        assert!(decode_commands(&mut Reader::new(&w.into_vec())).is_err());
        // child index out of range
        let mut w = Writer::new();
        w.varint(1);
        w.bytes(&push_node_trailing(&[9], 0));
        w.varint(0);
        assert!(decode_commands(&mut Reader::new(&w.into_vec())).is_err());
        // zero nodes
        let mut w = Writer::new();
        w.varint(0);
        w.varint(0);
        assert!(decode_commands(&mut Reader::new(&w.into_vec())).is_err());
        // unknown suggestion type
        let mut w = Writer::new();
        w.varint(2);
        w.bytes(&push_node_trailing(&[1], 0));
        w.bytes(&push_node_trailing(&[], 2 | FLAG_CUSTOM_SUGGESTIONS));
        w.utf("x");
        w.varint(62);
        w.varint(9);
        w.varint(0);
        assert!(decode_commands(&mut Reader::new(&w.into_vec())).is_err());
    }
}
