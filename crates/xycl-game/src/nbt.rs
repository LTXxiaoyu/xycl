//! Network NBT decoding for chat components and other server-sent tags.
//! Minecraft's network NBT is an unnamed tag: one type byte followed by the payload.
use crate::error::{Error, Result};
use crate::io::{Reader, Writer};

#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Nbt {
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self { Nbt::String(s) => Some(s), _ => None }
    }
}

pub fn read_nbt(r: &mut Reader<'_>) -> Result<Nbt> {
    let tag = r.read_u8()?;
    if tag == 0 { return Ok(Nbt::End); }
    read_payload(r, tag, 0)
}

fn tag_id(value: &Nbt) -> u8 {
    match value {
        Nbt::End => 0, Nbt::Byte(_) => 1, Nbt::Short(_) => 2, Nbt::Int(_) => 3, Nbt::Long(_) => 4,
        Nbt::Float(_) => 5, Nbt::Double(_) => 6, Nbt::ByteArray(_) => 7, Nbt::String(_) => 8,
        Nbt::List(_) => 9, Nbt::Compound(_) => 10, Nbt::IntArray(_) => 11, Nbt::LongArray(_) => 12,
    }
}

fn write_string(w: &mut Writer, s: &str) -> Result<()> {
    if s.len() > u16::MAX as usize {
        return Err(Error::Protocol("nbt string too long".into()));
    }
    w.u16(s.len() as u16);
    w.bytes(s.as_bytes());
    Ok(())
}

fn write_payload(w: &mut Writer, value: &Nbt) -> Result<()> {
    match value {
        Nbt::End => {}
        Nbt::Byte(v) => w.u8(*v as u8),
        Nbt::Short(v) => w.u16(*v as u16),
        Nbt::Int(v) => w.i32(*v),
        Nbt::Long(v) => w.i64(*v),
        Nbt::Float(v) => w.f32(*v),
        Nbt::Double(v) => w.f64(*v),
        Nbt::ByteArray(v) => { w.i32(v.len() as i32); w.bytes(v); }
        Nbt::String(v) => write_string(w, v)?,
        Nbt::List(items) => {
            let elem = items.first().map(tag_id).unwrap_or(0);
            if elem == 0 && !items.is_empty() {
                return Err(Error::Protocol("nbt list of end tags".into()));
            }
            w.u8(elem);
            w.i32(items.len() as i32);
            for item in items {
                if tag_id(item) != elem {
                    return Err(Error::Protocol("nbt list element types differ".into()));
                }
                write_payload(w, item)?;
            }
        }
        Nbt::Compound(entries) => {
            for (name, v) in entries {
                let t = tag_id(v);
                if t == 0 { continue; }
                w.u8(t);
                write_string(w, name)?;
                write_payload(w, v)?;
            }
            w.u8(0);
        }
        Nbt::IntArray(v) => { w.i32(v.len() as i32); for x in v { w.i32(*x); } }
        Nbt::LongArray(v) => { w.i32(v.len() as i32); for x in v { w.i64(*x); } }
    }
    Ok(())
}

/// Write a network NBT tag: one type byte followed by the unnamed payload.
pub fn write_nbt(w: &mut Writer, value: &Nbt) -> Result<()> {
    let tag = tag_id(value);
    w.u8(tag);
    if tag != 0 {
        write_payload(w, value)?;
    }
    Ok(())
}

fn read_string(r: &mut Reader<'_>) -> Result<String> {
    let len = r.read_u16()? as usize;
    let bytes = r.read_bytes(len)?;
    String::from_utf8(bytes.to_vec()).map_err(|_| Error::Protocol("invalid utf8 in nbt string".into()))
}

fn read_len(r: &mut Reader<'_>, max: usize) -> Result<usize> {
    let n = r.read_i32()?;
    if n < 0 || n as usize > max { return Err(Error::Protocol(format!("bad nbt length {n}"))); }
    Ok(n as usize)
}

fn read_payload(r: &mut Reader<'_>, tag: u8, depth: u32) -> Result<Nbt> {
    if depth > 512 { return Err(Error::Protocol("nbt too deep".into())); }
    Ok(match tag {
        1 => Nbt::Byte(r.read_u8()? as i8),
        2 => Nbt::Short(r.read_i16()?),
        3 => Nbt::Int(r.read_i32()?),
        4 => Nbt::Long(r.read_i64()?),
        5 => Nbt::Float(r.read_f32()?),
        6 => Nbt::Double(r.read_f64()?),
        7 => { let n = read_len(r, 16 * 1024 * 1024)?; Nbt::ByteArray(r.read_bytes(n)?.to_vec()) }
        8 => Nbt::String(read_string(r)?),
        9 => {
            let elem = r.read_u8()?;
            let n = read_len(r, 2_000_000)?;
            let mut items = Vec::with_capacity(n.min(4096));
            for _ in 0..n {
                if elem == 0 { items.push(Nbt::End); } else { items.push(read_payload(r, elem, depth + 1)?); }
            }
            Nbt::List(items)
        }
        10 => {
            let mut entries = Vec::new();
            loop {
                let t = r.read_u8()?;
                if t == 0 { break; }
                let name = read_string(r)?;
                let value = read_payload(r, t, depth + 1)?;
                entries.push((name, value));
            }
            Nbt::Compound(entries)
        }
        11 => {
            let n = read_len(r, 4 * 1024 * 1024)?;
            let mut values = Vec::with_capacity(n.min(4096));
            for _ in 0..n { values.push(r.read_i32()?); }
            Nbt::IntArray(values)
        }
        12 => {
            let n = read_len(r, 2 * 1024 * 1024)?;
            let mut values = Vec::with_capacity(n.min(4096));
            for _ in 0..n { values.push(r.read_i64()?); }
            Nbt::LongArray(values)
        }
        other => return Err(Error::Protocol(format!("unknown nbt tag {other}"))),
    })
}

/// Flatten a chat component encoded as NBT into plain text.
pub fn component_text(nbt: &Nbt) -> String {
    match nbt {
        Nbt::String(s) => s.clone(),
        Nbt::List(items) => items.iter().map(component_text).collect(),
        Nbt::Compound(_) => {
            let mut out = String::new();
            if let Some(Nbt::String(text)) = nbt.get("text") { out.push_str(text); }
            if let Some(translate) = nbt.get("translate").and_then(Nbt::as_str) {
                let args: Vec<String> = match nbt.get("with") {
                    Some(Nbt::List(items)) => items.iter().map(component_text).collect(),
                    _ => Vec::new(),
                };
                let mut rendered = translate.to_string();
                for (i, arg) in args.iter().enumerate() {
                    rendered = rendered.replace(&format!("%{}${}", i + 1, "s"), arg);
                    rendered = rendered.replace(&format!("%{}", i + 1), arg);
                }
                out.push_str(&rendered);
                if !args.is_empty() && !translate.contains('%') {
                    out.push('(');
                    out.push_str(&args.join(", "));
                    out.push(')');
                }
            }
            if let Some(Nbt::List(items)) = nbt.get("extra") {
                for item in items { out.push_str(&component_text(item)); }
            }
            out
        }
        _ => String::new(),
    }
}

/// Read a chat component from the wire and flatten it to text.
pub fn read_component(r: &mut Reader<'_>) -> Result<String> {
    let nbt = read_nbt(r)?;
    Ok(component_text(&nbt))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn compound(entries: &[(&str, Nbt)]) -> Vec<u8> {
        let mut w = Writer::new();
        w.u8(10);
        for (name, value) in entries {
            encode_named(&mut w, name, value);
        }
        w.u8(0);
        w.into_vec()
    }

    fn encode_named(w: &mut Writer, name: &str, value: &Nbt) {
        let tag = match value {
            Nbt::Byte(_) => 1, Nbt::Short(_) => 2, Nbt::Int(_) => 3, Nbt::Long(_) => 4,
            Nbt::Float(_) => 5, Nbt::Double(_) => 6, Nbt::ByteArray(_) => 7, Nbt::String(_) => 8,
            Nbt::List(_) => 9, Nbt::Compound(_) => 10, Nbt::IntArray(_) => 11, Nbt::LongArray(_) => 12,
            Nbt::End => 0,
        };
        w.u8(tag);
        w.u16(name.len() as u16);
        w.bytes(name.as_bytes());
        encode_payload(w, value);
    }

    fn encode_payload(w: &mut Writer, value: &Nbt) {
        match value {
            Nbt::End => {},
            Nbt::Byte(v) => w.u8(*v as u8),
            Nbt::Short(v) => w.u16(*v as u16),
            Nbt::Int(v) => w.i32(*v),
            Nbt::Long(v) => w.i64(*v),
            Nbt::Float(v) => w.f32(*v),
            Nbt::Double(v) => w.f64(*v),
            Nbt::ByteArray(v) => { w.i32(v.len() as i32); w.bytes(v); }
            Nbt::String(v) => { w.u16(v.len() as u16); w.bytes(v.as_bytes()); }
            Nbt::List(items) => {
                let elem = match items.first() {
                    Some(Nbt::String(_)) => 8, Some(Nbt::Compound(_)) => 10, Some(Nbt::Int(_)) => 3,
                    Some(Nbt::Byte(_)) => 1, Some(_) => 0, None => 0,
                };
                w.u8(elem);
                w.i32(items.len() as i32);
                for item in items { encode_payload(w, item); }
            }
            Nbt::Compound(entries) => {
                for (name, v) in entries { encode_named(w, name, v); }
                w.u8(0);
            }
            Nbt::IntArray(v) => { w.i32(v.len() as i32); for x in v { w.i32(*x); } }
            Nbt::LongArray(v) => { w.i32(v.len() as i32); for x in v { w.i64(*x); } }
        }
    }

    #[test]
    fn parses_text_and_extra() {
        let mut w = Writer::new();
        w.u8(10);
        encode_named(&mut w, "text", &Nbt::String("hello".into()));
        encode_named(&mut w, "extra", &Nbt::List(vec![
            Nbt::Compound(vec![("text".into(), Nbt::String(" world".into()))]),
            Nbt::Compound(vec![("text".into(), Nbt::String("!".into()))]),
        ]));
        w.u8(0);
        let mut bytes = w.into_vec();
        bytes.push(0x7f);
        let mut r = Reader::new(&bytes);
        assert_eq!(read_component(&mut r).unwrap(), "hello world!");
        assert_eq!(r.remaining(), 1);
    }

    #[test]
    fn parses_translate_with_args() {
        let mut w = Writer::new();
        w.u8(10);
        encode_named(&mut w, "translate", &Nbt::String("chat.type.text".into()));
        encode_named(&mut w, "with", &Nbt::List(vec![Nbt::String("Steve".into()), Nbt::String("hi".into())]));
        w.u8(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        assert_eq!(read_component(&mut r).unwrap(), "chat.type.text(Steve, hi)");
        let mut w = Writer::new();
        w.u8(10);
        encode_named(&mut w, "translate", &Nbt::String("%1$s joined".into()));
        encode_named(&mut w, "with", &Nbt::List(vec![Nbt::String("Alex".into())]));
        w.u8(0);
        let bytes = w.into_vec();
        let mut r = Reader::new(&bytes);
        assert_eq!(read_component(&mut r).unwrap(), "Alex joined");
    }

    #[test]
    fn empty_tag_is_end() {
        let mut r = Reader::new(&[0]);
        assert_eq!(read_nbt(&mut r).unwrap(), Nbt::End);
    }

    #[test]
    fn encoded_compound_roundtrips_through_tree() {
        let bytes = compound(&[("text", Nbt::String("x".into())), ("n", Nbt::Int(7))]);
        let mut r = Reader::new(&bytes);
        let nbt = read_nbt(&mut r).unwrap();
        assert_eq!(nbt.get("n"), Some(&Nbt::Int(7)));
        assert_eq!(component_text(&nbt), "x");
    }
}
