//! 26.4 dialogs: SHOW_DIALOG holder references, the data-driven dialog definition
//! (notice/confirmation/multi_action/server_links/dialog_list), actions and inputs.
use crate::error::{Error, Result};
use crate::io::Reader;
use crate::nbt::{component_text, read_nbt, Nbt};

/// How the shown dialog was addressed by the server (or by a ShowDialog action).
#[derive(Clone, Debug, PartialEq)]
pub enum DialogRef {
    /// Holder id in the dialog registry, already offset back from the wire value.
    Registry(i32),
    /// Registry name used by NBT dialog holders (never on the wire for SHOW_DIALOG).
    Named(String),
    /// Inline dialog definition, encoded as network NBT.
    Inline(Nbt),
}

/// Decode a `Holder<Dialog>` stream codec: VarInt id, 0 means inline NBT follows,
/// otherwise the id is the registry index plus one.
pub fn decode_show_dialog(r: &mut Reader<'_>) -> Result<DialogRef> {
    let id = r.read_varint()?;
    if id == 0 {
        Ok(DialogRef::Inline(read_nbt(r)?))
    } else if id > 0 {
        Ok(DialogRef::Registry(id - 1))
    } else {
        Err(Error::Protocol(format!("bad dialog holder id {id}")))
    }
}

/// Give an identifier its default `minecraft:` namespace when it has none.
pub fn normalize_identifier(id: &str) -> String {
    if id.contains(':') { id.to_string() } else { format!("minecraft:{id}") }
}

fn strip_namespace(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

/// What happens to the dialog after an action button or Escape is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterAction { Close, None, WaitForResponse }
impl AfterAction {
    pub fn name(self) -> &'static str {
        match self { AfterAction::Close => "close", AfterAction::None => "none", AfterAction::WaitForResponse => "wait_for_response" }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogButtonRole { Main, Exit, Entry }
impl DialogButtonRole {
    pub fn name(self) -> &'static str {
        match self { DialogButtonRole::Main => "main", DialogButtonRole::Exit => "exit", DialogButtonRole::Entry => "entry" }
    }
}

/// A parsed dialog action (`minecraft:` click events plus the two dynamic kinds).
#[derive(Clone, Debug, PartialEq)]
pub enum DialogClick {
    RunCommand(String),
    SuggestCommand(String),
    OpenUrl(String),
    ShowDialog(DialogRef),
    ChangePage(i32),
    CopyToClipboard(String),
    Custom { id: String, payload: Option<Nbt> },
    DynamicRunCommand { template: String },
    DynamicCustom { id: String, additions: Option<Nbt> },
}
impl DialogClick {
    pub fn kind_name(&self) -> &'static str {
        match self {
            DialogClick::RunCommand(_) => "run_command",
            DialogClick::SuggestCommand(_) => "suggest_command",
            DialogClick::OpenUrl(_) => "open_url",
            DialogClick::ShowDialog(_) => "show_dialog",
            DialogClick::ChangePage(_) => "change_page",
            DialogClick::CopyToClipboard(_) => "copy_to_clipboard",
            DialogClick::Custom { .. } => "custom",
            DialogClick::DynamicRunCommand { .. } => "dynamic/run_command",
            DialogClick::DynamicCustom { .. } => "dynamic/custom",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DialogButton {
    pub label: String,
    pub tooltip: Option<String>,
    pub width: i32,
    pub role: DialogButtonRole,
    pub action: Option<DialogClick>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DialogBody {
    Plain { contents: String, width: i32 },
    Item {
        /// Normalized item identifier ("minecraft:apple").
        item: String,
        count: i32,
        components: Option<Nbt>,
        description: Option<String>,
        show_decorations: bool,
        show_tooltip: bool,
        width: i32,
        height: i32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DialogOption { pub id: String, pub label: String }

#[derive(Clone, Debug, PartialEq)]
pub enum InputControl {
    Boolean { initial: bool, on_true: String, on_false: String },
    NumberRange { width: i32, label_format: String, start: f32, end: f32, initial: Option<f32>, step: Option<f32> },
    SingleOption { width: i32, label_visible: bool, options: Vec<DialogOption>, initial: usize },
    Text { width: i32, label_visible: bool, initial: String, max_length: i32, multiline: bool },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DialogInput { pub key: String, pub label: String, pub control: InputControl }

impl DialogInput {
    /// Value submitted if the player never edits this input.
    pub fn initial_value(&self) -> String {
        match &self.control {
            InputControl::Boolean { initial, on_true, on_false } => if *initial { on_true.clone() } else { on_false.clone() },
            InputControl::NumberRange { start, end, initial, .. } => format_number(initial.unwrap_or((*start + *end) / 2.0)),
            InputControl::SingleOption { options, initial, .. } => options.get(*initial).map(|o| o.id.clone()).unwrap_or_default(),
            InputControl::Text { initial, .. } => initial.clone(),
        }
    }
    /// Whether `value` is acceptable for this control (text length is clamped, not rejected).
    pub fn accepts(&self, value: &str) -> bool {
        match &self.control {
            InputControl::Boolean { on_true, on_false, .. } => value == on_true || value == on_false,
            InputControl::NumberRange { start, end, step, .. } => {
                let Ok(v) = value.trim().parse::<f32>() else { return false };
                if !v.is_finite() { return false; }
                let (lo, hi) = if start <= end { (*start, *end) } else { (*end, *start) };
                if v < lo || v > hi { return false; }
                match step { Some(s) if *s > 0.0 => ((v - *start) / *s - ((v - *start) / *s).round()).abs() < 1e-3, _ => true }
            }
            InputControl::SingleOption { options, .. } => options.iter().any(|o| o.id == value),
            InputControl::Text { max_length, .. } => value.chars().count() <= *max_length as usize,
        }
    }
    pub fn type_name(&self) -> &'static str {
        match &self.control {
            InputControl::Boolean { .. } => "boolean",
            InputControl::NumberRange { .. } => "number_range",
            InputControl::SingleOption { .. } => "single_option",
            InputControl::Text { .. } => "text",
        }
    }
}

pub fn format_number(v: f32) -> String {
    let s = format!("{v}");
    if s == "-0" { "0".to_string() } else { s }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DialogListSource {
    /// `#namespace:tag` filtered dialog tag.
    Tag(String),
    /// Explicit dialog holders (named, registry id or inline).
    Dialogs(Vec<DialogRef>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum DialogKind {
    Notice,
    Confirmation,
    MultiAction { columns: i32 },
    ServerLinks { columns: i32, button_width: i32 },
    DialogList { columns: i32, button_width: i32, source: DialogListSource },
}
impl DialogKind {
    pub fn name(&self) -> &'static str {
        match self {
            DialogKind::Notice => "notice",
            DialogKind::Confirmation => "confirmation",
            DialogKind::MultiAction { .. } => "multi_action",
            DialogKind::ServerLinks { .. } => "server_links",
            DialogKind::DialogList { .. } => "dialog_list",
        }
    }
    pub fn columns(&self) -> i32 {
        match self {
            DialogKind::Notice | DialogKind::Confirmation => 1,
            DialogKind::MultiAction { columns } | DialogKind::ServerLinks { columns, .. } | DialogKind::DialogList { columns, .. } => *columns,
        }
    }
    pub fn button_width(&self) -> i32 {
        match self {
            DialogKind::ServerLinks { button_width, .. } | DialogKind::DialogList { button_width, .. } => *button_width,
            _ => 150,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dialog {
    pub title: String,
    pub external_title: Option<String>,
    pub can_close_with_escape: bool,
    pub pause: bool,
    pub after_action: AfterAction,
    pub body: Vec<DialogBody>,
    pub inputs: Vec<DialogInput>,
    pub kind: DialogKind,
    /// Main action buttons: Notice's action, Confirmation's yes/no, MultiAction's actions.
    pub buttons: Vec<DialogButton>,
    /// Optional exit button of list dialogs (MultiAction/ServerLinks/DialogList).
    pub exit_button: Option<DialogButton>,
}

impl Dialog {
    pub fn external_name(&self) -> &str {
        self.external_title.as_deref().unwrap_or(&self.title)
    }
    /// The action performed when the dialog is cancelled (Escape / close).
    pub fn on_cancel(&self) -> Option<DialogClick> {
        match self.kind {
            DialogKind::Notice => self.buttons.first().and_then(|b| b.action.clone()),
            DialogKind::Confirmation => self.buttons.get(1).and_then(|b| b.action.clone()),
            _ => self.exit_button.as_ref().and_then(|b| b.action.clone()),
        }
    }
}

/// The dialog currently on screen after resolving list entries and seeding inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveDialog {
    pub source: DialogRef,
    pub dialog: Dialog,
    /// (input key, current value) in dialog input order.
    pub inputs: Vec<(String, String)>,
    /// Display order: main buttons, exit button, then list entries.
    pub buttons: Vec<DialogButton>,
}

fn text_of(v: Option<&Nbt>) -> String {
    let Some(v) = v else { return String::new() };
    let text = component_text(v);
    match text.as_str() {
        "gui.ok" => "确定".to_string(),
        "gui.cancel" => "取消".to_string(),
        "gui.back" => "返回".to_string(),
        "gui.done" => "完成".to_string(),
        "gui.yes" => "是".to_string(),
        "gui.no" => "否".to_string(),
        "gui.continue" => "继续".to_string(),
        "menu.returnToGame" => "回到游戏".to_string(),
        "menu.returnToMenu" => "回到主菜单".to_string(),
        _ => text,
    }
}

fn num_f64(v: Option<&Nbt>) -> Option<f64> {
    match v? {
        Nbt::Byte(b) => Some(*b as f64),
        Nbt::Short(s) => Some(*s as f64),
        Nbt::Int(i) => Some(*i as f64),
        Nbt::Long(l) => Some(*l as f64),
        Nbt::Float(f) => Some(*f as f64),
        Nbt::Double(d) => Some(*d),
        _ => None,
    }
}

fn nbt_i32(v: Option<&Nbt>, default: i32) -> i32 {
    num_f64(v).map(|n| n as i32).unwrap_or(default)
}
fn nbt_f32(v: Option<&Nbt>) -> Option<f32> { num_f64(v).map(|n| n as f32).filter(|n| n.is_finite()) }
fn nbt_bool(v: Option<&Nbt>, default: bool) -> bool {
    match v { Some(Nbt::Byte(b)) => *b != 0, _ => default }
}

fn req_str<'a>(v: &'a Nbt, key: &str) -> Result<&'a str> {
    v.get(key).and_then(Nbt::as_str).ok_or_else(|| Error::Protocol(format!("dialog missing string field {key}")))
}

fn parse_dialog_holder(v: &Nbt) -> Result<DialogRef> {
    match v {
        Nbt::String(name) => Ok(DialogRef::Named(normalize_identifier(name))),
        Nbt::Compound(entries) if entries.len() == 1 && entries[0].0.is_empty() => match &entries[0].1 {
            Nbt::String(name) => Ok(DialogRef::Named(normalize_identifier(name))),
            _ => Err(Error::Protocol("bad dialog holder reference".into())),
        },
        Nbt::Compound(_) => Ok(DialogRef::Inline(v.clone())),
        _ => Err(Error::Protocol("bad dialog holder".into())),
    }
}

fn parse_action(v: Option<&Nbt>) -> Result<Option<DialogClick>> {
    let Some(v) = v else { return Ok(None) };
    let ty = v.get("type").and_then(Nbt::as_str).ok_or_else(|| Error::Protocol("dialog action missing type".into()))?;
    let action = match strip_namespace(ty) {
        "run_command" => DialogClick::RunCommand(req_str(v, "command")?.to_string()),
        "suggest_command" => DialogClick::SuggestCommand(req_str(v, "command")?.to_string()),
        "open_url" => DialogClick::OpenUrl(req_str(v, "url")?.to_string()),
        "show_dialog" => {
            let holder = v.get("dialog").ok_or_else(|| Error::Protocol("show_dialog action missing dialog".into()))?;
            DialogClick::ShowDialog(parse_dialog_holder(holder)?)
        }
        "change_page" => DialogClick::ChangePage(nbt_i32(v.get("page"), 0)),
        "copy_to_clipboard" => DialogClick::CopyToClipboard(req_str(v, "value")?.to_string()),
        "custom" => DialogClick::Custom {
            id: normalize_identifier(req_str(v, "id")?),
            payload: v.get("payload").cloned(),
        },
        "dynamic/run_command" => DialogClick::DynamicRunCommand { template: req_str(v, "template")?.to_string() },
        "dynamic/custom" => DialogClick::DynamicCustom {
            id: normalize_identifier(req_str(v, "id")?),
            additions: v.get("additions").cloned(),
        },
        other => return Err(Error::Protocol(format!("unsupported dialog action type {other}"))),
    };
    Ok(Some(action))
}

fn parse_button(v: Option<&Nbt>, role: DialogButtonRole) -> Result<DialogButton> {
    let v = v.ok_or_else(|| Error::Protocol("dialog missing button".into()))?;
    let label = v.get("label").ok_or_else(|| Error::Protocol("dialog button missing label".into()))?;
    Ok(DialogButton {
        label: text_of(Some(label)),
        tooltip: v.get("tooltip").map(|t| text_of(Some(t))),
        width: nbt_i32(v.get("width"), 150).clamp(1, 1024),
        role,
        action: parse_action(v.get("action"))?,
    })
}

fn default_ok_button() -> DialogButton {
    DialogButton {
        label: text_of(Some(&Nbt::String("gui.ok".into()))),
        tooltip: None,
        width: 150,
        role: DialogButtonRole::Main,
        action: None,
    }
}

fn parse_plain_message(v: &Nbt) -> (String, i32) {
    if let Some(contents) = v.get("contents") {
        (text_of(Some(contents)), nbt_i32(v.get("width"), 200).clamp(1, 1024))
    } else {
        (text_of(Some(v)), 200)
    }
}

fn parse_item_template(v: &Nbt) -> Result<(String, i32, Option<Nbt>)> {
    match v {
        Nbt::String(id) => Ok((normalize_identifier(id), 1, None)),
        Nbt::Compound(_) => {
            let id = req_str(v, "id")?;
            let count = nbt_i32(v.get("count"), 1).max(1);
            Ok((normalize_identifier(id), count, v.get("components").cloned()))
        }
        _ => Err(Error::Protocol("bad dialog item stack template".into())),
    }
}

fn parse_body_entry(v: &Nbt) -> Result<DialogBody> {
    let ty = v.get("type").and_then(Nbt::as_str);
    match ty.map(strip_namespace) {
        Some("item") => {
            let item = v.get("item").ok_or_else(|| Error::Protocol("item body missing item".into()))?;
            let (item, count, components) = parse_item_template(item)?;
            Ok(DialogBody::Item {
                item,
                count,
                components,
                description: v.get("description").map(|d| parse_plain_message(d).0),
                show_decorations: nbt_bool(v.get("show_decorations"), true),
                show_tooltip: nbt_bool(v.get("show_tooltip"), true),
                width: nbt_i32(v.get("width"), 16).clamp(1, 256),
                height: nbt_i32(v.get("height"), 16).clamp(1, 256),
            })
        }
        Some("plain_message") => {
            let contents = v.get("contents").ok_or_else(|| Error::Protocol("plain_message body missing contents".into()))?;
            Ok(DialogBody::Plain { contents: text_of(Some(contents)), width: nbt_i32(v.get("width"), 200).clamp(1, 1024) })
        }
        None if v.get("contents").is_some() => Ok(DialogBody::Plain {
            contents: text_of(v.get("contents")),
            width: nbt_i32(v.get("width"), 200).clamp(1, 1024),
        }),
        None => Ok(DialogBody::Plain { contents: text_of(Some(v)), width: 200 }),
        Some(other) => Err(Error::Protocol(format!("unsupported dialog body type {other}"))),
    }
}

fn parse_input(v: &Nbt) -> Result<DialogInput> {
    let key = req_str(v, "key")?.to_string();
    let label = text_of(v.get("label"));
    let ty = v.get("type").and_then(Nbt::as_str).ok_or_else(|| Error::Protocol("dialog input missing type".into()))?;
    let control = match strip_namespace(ty) {
        "boolean" => InputControl::Boolean {
            initial: nbt_bool(v.get("initial"), false),
            on_true: v.get("on_true").and_then(Nbt::as_str).unwrap_or("true").to_string(),
            on_false: v.get("on_false").and_then(Nbt::as_str).unwrap_or("false").to_string(),
        },
        "number_range" => {
            let start = nbt_f32(v.get("start")).ok_or_else(|| Error::Protocol("number_range input missing start".into()))?;
            let end = nbt_f32(v.get("end")).ok_or_else(|| Error::Protocol("number_range input missing end".into()))?;
            let step = nbt_f32(v.get("step")).filter(|s| *s > 0.0);
            InputControl::NumberRange {
                width: nbt_i32(v.get("width"), 200).clamp(1, 1024),
                label_format: v.get("label_format").and_then(Nbt::as_str).unwrap_or("options.generic_value").to_string(),
                start,
                end,
                initial: nbt_f32(v.get("initial")),
                step,
            }
        }
        "single_option" => {
            let mut options = Vec::new();
            let mut initial = 0usize;
            if let Some(Nbt::List(items)) = v.get("options") {
                for (i, item) in items.iter().enumerate() {
                    let id = match item {
                        Nbt::String(id) => id.clone(),
                        _ => req_str(item, "id")?.to_string(),
                    };
                    let display = match item {
                        Nbt::Compound(_) => item.get("display").map(|d| text_of(Some(d))).filter(|s| !s.is_empty()).unwrap_or_else(|| id.clone()),
                        _ => id.clone(),
                    };
                    if nbt_bool(item.get("initial"), false) { initial = i; }
                    options.push(DialogOption { id, label: display });
                }
            }
            InputControl::SingleOption {
                width: nbt_i32(v.get("width"), 200).clamp(1, 1024),
                label_visible: nbt_bool(v.get("label_visible"), true),
                initial,
                options,
            }
        }
        "text" => InputControl::Text {
            width: nbt_i32(v.get("width"), 200).clamp(1, 1024),
            label_visible: nbt_bool(v.get("label_visible"), true),
            initial: v.get("initial").and_then(Nbt::as_str).unwrap_or("").to_string(),
            max_length: nbt_i32(v.get("max_length"), 32).max(1),
            multiline: matches!(v.get("multiline"), Some(Nbt::Compound(_))),
        },
        other => return Err(Error::Protocol(format!("unsupported dialog input type {other}"))),
    };
    Ok(DialogInput { key, label, control })
}

/// Parse a dialog definition (network NBT or a registry entry's NBT).
pub fn parse_dialog(nbt: &Nbt) -> Result<Dialog> {
    let ty = nbt.get("type").and_then(Nbt::as_str).ok_or_else(|| Error::Protocol("dialog missing type".into()))?;
    let title = text_of(nbt.get("title"));
    let external_title = nbt.get("external_title").map(|t| text_of(Some(t)));
    let can_close_with_escape = nbt_bool(nbt.get("can_close_with_escape"), true);
    let pause = nbt_bool(nbt.get("pause"), true);
    let after_action = match nbt.get("after_action").and_then(Nbt::as_str).map(strip_namespace) {
        None | Some("close") => AfterAction::Close,
        Some("none") => AfterAction::None,
        Some("wait_for_response") => AfterAction::WaitForResponse,
        Some(other) => return Err(Error::Protocol(format!("unsupported after_action {other}"))),
    };
    let body = match nbt.get("body") {
        None => Vec::new(),
        Some(Nbt::List(items)) => items.iter().map(parse_body_entry).collect::<Result<Vec<_>>>()?,
        Some(single) => vec![parse_body_entry(single)?],
    };
    let mut inputs = Vec::new();
    if let Some(Nbt::List(items)) = nbt.get("inputs") {
        for item in items { inputs.push(parse_input(item)?); }
    }
    let columns = |default: i32| nbt_i32(nbt.get("columns"), default).clamp(1, 16);
    let (kind, buttons, exit_button) = match strip_namespace(ty) {
        "notice" => {
            let button = match nbt.get("action") {
                Some(v) => parse_button(Some(v), DialogButtonRole::Main)?,
                None => default_ok_button(),
            };
            (DialogKind::Notice, vec![button], None)
        }
        "confirmation" => {
            let yes = parse_button(nbt.get("yes"), DialogButtonRole::Main)?;
            let no = parse_button(nbt.get("no"), DialogButtonRole::Main)?;
            (DialogKind::Confirmation, vec![yes, no], None)
        }
        "multi_action" => {
            let mut buttons = Vec::new();
            let Some(Nbt::List(items)) = nbt.get("actions") else { return Err(Error::Protocol("multi_action dialog missing actions".into())) };
            if items.is_empty() { return Err(Error::Protocol("multi_action dialog has no actions".into())); }
            for item in items { buttons.push(parse_button(Some(item), DialogButtonRole::Main)?); }
            let exit = nbt.get("exit_action").map(|e| parse_button(Some(e), DialogButtonRole::Exit)).transpose()?;
            (DialogKind::MultiAction { columns: columns(2) }, buttons, exit)
        }
        "server_links" => {
            let exit = nbt.get("exit_action").map(|e| parse_button(Some(e), DialogButtonRole::Exit)).transpose()?;
            let width = nbt_i32(nbt.get("button_width"), 150).clamp(1, 1024);
            (DialogKind::ServerLinks { columns: columns(2), button_width: width }, Vec::new(), exit)
        }
        "dialog_list" => {
            let source = match nbt.get("dialogs").ok_or_else(|| Error::Protocol("dialog_list missing dialogs".into()))? {
                Nbt::String(tag) if tag.starts_with('#') => DialogListSource::Tag(normalize_identifier(&tag[1..])),
                Nbt::List(items) => DialogListSource::Dialogs(items.iter().map(parse_dialog_holder).collect::<Result<Vec<_>>>()?),
                _ => return Err(Error::Protocol("bad dialog_list dialogs holder set".into())),
            };
            let exit = nbt.get("exit_action").map(|e| parse_button(Some(e), DialogButtonRole::Exit)).transpose()?;
            let width = nbt_i32(nbt.get("button_width"), 150).clamp(1, 1024);
            (DialogKind::DialogList { columns: columns(2), button_width: width, source }, Vec::new(), exit)
        }
        other => return Err(Error::Protocol(format!("unsupported dialog type {other}"))),
    };
    Ok(Dialog { title, external_title, can_close_with_escape, pause, after_action, body, inputs, kind, buttons, exit_button })
}

/// Substitute `$(key)` macro placeholders (StringTemplate syntax) with dialog input
/// values; unknown names become empty. `$` not followed by `(` stays literal.
pub fn substitute_template(template: &str, values: &[(String, String)]) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '(' {
            if let Some(rel) = chars[i + 2..].iter().position(|c| *c == ')') {
                let name: String = chars[i + 2..i + 2 + rel].iter().collect();
                if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                    if let Some((_, value)) = values.iter().find(|(k, _)| k == &name) {
                        out.push_str(value);
                    }
                    i += rel + 3;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Payload of a dynamic/custom action: the additions compound plus the dialog's current
/// input values as string tags.
pub fn custom_payload_with_inputs(additions: Option<&Nbt>, inputs: &[(String, String)]) -> Nbt {
    let mut entries = match additions {
        Some(Nbt::Compound(entries)) => entries.clone(),
        _ => Vec::new(),
    };
    for (key, value) in inputs {
        entries.retain(|(name, _)| name != key);
        entries.push((key.clone(), Nbt::String(value.clone())));
    }
    Nbt::Compound(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;
    use crate::nbt::write_nbt;

    fn parse(writer: impl FnOnce(&mut Writer)) -> Dialog {
        let mut w = Writer::new();
        writer(&mut w);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        let nbt = read_nbt(&mut r).unwrap();
        parse_dialog(&nbt).unwrap()
    }

    fn component(text: &str) -> Nbt {
        Nbt::Compound(vec![("text".into(), Nbt::String(text.into()))])
    }

    fn add(w: &mut Writer, name: &str, value: &Nbt) {
        let mut buffer = Writer::new();
        write_nbt(&mut buffer, &Nbt::Compound(vec![(name.to_string(), value.clone())])).unwrap();
        let bytes = buffer.into_vec();
        w.bytes(&bytes[1..bytes.len() - 1]);
    }

    fn compound(w: &mut Writer, entries: &[(&str, Nbt)]) {
        w.u8(10);
        for (name, value) in entries { add(w, name, value); }
        w.u8(0);
    }

    #[test]
    fn decode_registry_dialog_holder() {
        let mut w = Writer::new();
        w.varint(5);
        assert_eq!(decode_show_dialog(&mut Reader::new(&w.into_vec())).unwrap(), DialogRef::Registry(4));
    }

    #[test]
    fn decode_inline_dialog_nbt() {
        let mut w = Writer::new();
        w.varint(0);
        w.u8(8); w.u16(4); w.bytes(b"test");
        assert_eq!(decode_show_dialog(&mut Reader::new(&w.into_vec())).unwrap(), DialogRef::Inline(Nbt::String("test".into())));
    }

    #[test]
    fn reject_negative_dialog_id() {
        let mut w = Writer::new();
        w.varint(-1);
        assert!(decode_show_dialog(&mut Reader::new(&w.into_vec())).is_err());
    }

    #[test]
    fn notice_dialog_uses_default_ok_button() {
        let dialog = parse(|w| compound(w, &[
            ("type", Nbt::String("minecraft:notice".into())),
            ("title", component("欢迎")),
            ("body", Nbt::Compound(vec![
                ("type".into(), Nbt::String("minecraft:plain_message".into())),
                ("contents".into(), component("第一行")),
                ("width".into(), Nbt::Int(300)),
            ])),
        ]));
        assert_eq!(dialog.kind, DialogKind::Notice);
        assert_eq!(dialog.title, "欢迎");
        assert_eq!(dialog.body, vec![DialogBody::Plain { contents: "第一行".into(), width: 300 }]);
        assert_eq!(dialog.buttons.len(), 1);
        assert_eq!(dialog.buttons[0].label, "确定");
        assert_eq!(dialog.buttons[0].action, None);
        assert_eq!(dialog.after_action, AfterAction::Close);
    }

    #[test]
    fn confirmation_and_multi_action_buttons() {
        let yes = Nbt::Compound(vec![("label".into(), component("接受")), ("action".into(), Nbt::Compound(vec![
            ("type".into(), Nbt::String("run_command".into())),
            ("command".into(), Nbt::String("/say ok".into())),
        ]))]);
        let confirm = parse(|w| compound(w, &[
            ("type", Nbt::String("confirmation".into())),
            ("title", component("确认")),
            ("yes", yes.clone()),
            ("no", Nbt::Compound(vec![("label".into(), component("拒绝"))])),
        ]));
        assert_eq!(confirm.kind, DialogKind::Confirmation);
        assert_eq!(confirm.buttons[0].label, "接受");
        assert_eq!(confirm.buttons[0].action, Some(DialogClick::RunCommand("/say ok".into())));
        assert_eq!(confirm.on_cancel(), None);
        let multi = parse(|w| compound(w, &[
            ("type", Nbt::String("multi_action".into())),
            ("title", component("菜单")),
            ("columns", Nbt::Int(3)),
            ("actions", Nbt::List(vec![yes.clone()])),
            ("exit_action", Nbt::Compound(vec![("label".into(), component("关闭"))])),
        ]));
        assert_eq!(multi.kind, DialogKind::MultiAction { columns: 3 });
        assert_eq!(multi.exit_button.as_ref().unwrap().label, "关闭");
        assert_eq!(multi.exit_button.as_ref().unwrap().role, DialogButtonRole::Exit);
        assert_eq!(multi.on_cancel(), None);
    }

    #[test]
    fn parses_inputs_and_initial_values() {
        let bool_input = Nbt::Compound(vec![
            ("key".into(), Nbt::String("flag".into())),
            ("type".into(), Nbt::String("boolean".into())),
            ("label".into(), component("开关")),
            ("on_true".into(), Nbt::String("on".into())),
            ("on_false".into(), Nbt::String("off".into())),
        ]);
        let number = Nbt::Compound(vec![
            ("key".into(), Nbt::String("count".into())),
            ("type".into(), Nbt::String("number_range".into())),
            ("label".into(), component("数量")),
            ("start".into(), Nbt::Float(1.0)),
            ("end".into(), Nbt::Float(5.0)),
            ("initial".into(), Nbt::Float(3.0)),
            ("step".into(), Nbt::Float(1.0)),
        ]);
        let option = Nbt::Compound(vec![
            ("key".into(), Nbt::String("mode".into())),
            ("type".into(), Nbt::String("single_option".into())),
            ("label".into(), component("模式")),
            ("options".into(), Nbt::List(vec![
                Nbt::Compound(vec![("id".into(), Nbt::String("fast".into()))]),
                Nbt::Compound(vec![("id".into(), Nbt::String("slow".into())), ("display".into(), component("慢")), ("initial".into(), Nbt::Byte(1))]),
            ])),
        ]);
        let text = Nbt::Compound(vec![
            ("key".into(), Nbt::String("name".into())),
            ("type".into(), Nbt::String("text".into())),
            ("label".into(), component("名字")),
            ("initial".into(), Nbt::String("Alex".into())),
            ("max_length".into(), Nbt::Int(8)),
        ]);
        let dialog = parse(|w| compound(w, &[
            ("type", Nbt::String("notice".into())),
            ("title", component("输入")),
            ("inputs", Nbt::List(vec![bool_input, number, option, text])),
        ]));
        assert_eq!(dialog.inputs.len(), 4);
        assert_eq!(dialog.inputs[0].initial_value(), "off");
        assert_eq!(dialog.inputs[1].initial_value(), "3");
        assert_eq!(dialog.inputs[2].initial_value(), "slow");
        assert_eq!(dialog.inputs[3].initial_value(), "Alex");
        assert!(dialog.inputs[1].accepts("4"));
        assert!(!dialog.inputs[1].accepts("2.5"));
        assert!(!dialog.inputs[1].accepts("9"));
        assert!(!dialog.inputs[3].accepts("Alexander"));
        assert!(dialog.inputs[0].accepts("on"));
        assert!(!dialog.inputs[0].accepts("true"));
    }

    #[test]
    fn parses_actions_bodies_and_dialog_list_tag() {
        let custom = Nbt::Compound(vec![
            ("label".into(), component("自定义")),
            ("action".into(), Nbt::Compound(vec![
                ("type".into(), Nbt::String("custom".into())),
                ("id".into(), Nbt::String("example:click".into())),
                ("payload".into(), Nbt::Compound(vec![("n".into(), Nbt::Int(3))])),
            ])),
        ]);
        let dynamic = Nbt::Compound(vec![
            ("label".into(), component("动态")),
            ("action".into(), Nbt::Compound(vec![
                ("type".into(), Nbt::String("dynamic/custom".into())),
                ("id".into(), Nbt::String("example:all".into())),
                ("additions".into(), Nbt::Compound(vec![("fixed".into(), Nbt::Int(1))])),
            ])),
        ]);
        let dialog = parse(|w| compound(w, &[
            ("type", Nbt::String("multi_action".into())),
            ("title", component("动作")),
            ("body", Nbt::List(vec![Nbt::Compound(vec![
                ("type".into(), Nbt::String("item".into())),
                ("item".into(), Nbt::String("apple".into())),
                ("description".into(), Nbt::Compound(vec![("contents".into(), component("描述")), ("width".into(), Nbt::Int(120))])),
            ])])),
            ("actions", Nbt::List(vec![custom, dynamic])),
        ]));
        assert_eq!(dialog.buttons[0].action, Some(DialogClick::Custom { id: "example:click".into(), payload: Some(Nbt::Compound(vec![("n".into(), Nbt::Int(3))])) }));
        assert_eq!(dialog.buttons[1].action, Some(DialogClick::DynamicCustom { id: "example:all".into(), additions: Some(Nbt::Compound(vec![("fixed".into(), Nbt::Int(1))])) }));
        assert_eq!(dialog.body, vec![DialogBody::Item {
            item: "minecraft:apple".into(), count: 1, components: None, description: Some("描述".into()),
            show_decorations: true, show_tooltip: true, width: 16, height: 16,
        }]);
        let listed = parse(|w| compound(w, &[
            ("type", Nbt::String("server_links".into())),
            ("title", component("链接")),
            ("button_width", Nbt::Int(180)),
        ]));
        assert_eq!(listed.kind, DialogKind::ServerLinks { columns: 2, button_width: 180 });
        let tag_list = parse(|w| compound(w, &[
            ("type", Nbt::String("dialog_list".into())),
            ("title", component("列表")),
            ("dialogs", Nbt::String("#example:menu".into())),
        ]));
        assert_eq!(tag_list.kind, DialogKind::DialogList { columns: 2, button_width: 150, source: DialogListSource::Tag("example:menu".into()) });
        let inline_dialog = Nbt::Compound(vec![
            ("type".into(), Nbt::String("notice".into())),
            ("title".into(), component("内联")),
        ]);
        let mixed = parse(|w| compound(w, &[
            ("type", Nbt::String("dialog_list".into())),
            ("title", component("列表")),
            ("dialogs", Nbt::List(vec![
                Nbt::Compound(vec![("".into(), Nbt::String("example:menu".into()))]),
                inline_dialog.clone(),
            ])),
        ]));
        assert_eq!(mixed.kind, DialogKind::DialogList {
            columns: 2, button_width: 150,
            source: DialogListSource::Dialogs(vec![DialogRef::Named("example:menu".into()), DialogRef::Inline(inline_dialog)]),
        });
    }

    #[test]
    fn substitutes_template_and_merges_dynamic_payload() {
        let inputs = vec![("who".to_string(), "Alex".to_string()), ("n".to_string(), "3".to_string())];
        assert_eq!(substitute_template("/give $(who) stone $(n) $(missing)", &inputs), "/give Alex stone 3 ");
        assert_eq!(substitute_template("no placeholders $(unclosed", &inputs), "no placeholders $(unclosed");
        assert_eq!(substitute_template("cost $5 and ${x}", &inputs), "cost $5 and ${x}");
        let payload = custom_payload_with_inputs(Some(&Nbt::Compound(vec![("fixed".into(), Nbt::Int(1)), ("n".into(), Nbt::Int(9))])), &inputs);
        assert_eq!(payload, Nbt::Compound(vec![("fixed".into(), Nbt::Int(1)), ("who".into(), Nbt::String("Alex".into())), ("n".into(), Nbt::String("3".into()))]));
    }
}
