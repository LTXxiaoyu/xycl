//! ClientboundShowDialogPacket (26.4): a dialog holder, either inline NBT or a registry reference.
use crate::error::{Error, Result};
use crate::io::Reader;
use crate::nbt::{read_nbt, Nbt};

/// How the shown dialog was addressed by the server.
#[derive(Clone, Debug, PartialEq)]
pub enum DialogRef {
    /// Holder id in the dialog registry, already offset back from the wire value.
    Registry(i32),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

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
        // network NBT string tag: type 8 then UTF-16 length (big endian) + bytes
        w.u8(8); w.u16(4); w.bytes(b"test");
        assert_eq!(decode_show_dialog(&mut Reader::new(&w.into_vec())).unwrap(), DialogRef::Inline(Nbt::String("test".into())));
    }

    #[test]
    fn reject_negative_dialog_id() {
        let mut w = Writer::new();
        w.varint(-1);
        assert!(decode_show_dialog(&mut Reader::new(&w.into_vec())).is_err());
    }
}
