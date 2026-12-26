use crate::error::{Error, Result};

pub struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self { Self { buf, pos: 0 } }
    pub fn position(&self) -> usize { self.pos }
    pub fn remaining(&self) -> usize { self.buf.len() - self.pos }
    pub fn rest(&self) -> &'a [u8] { &self.buf[self.pos..] }
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n { return Err(Error::Protocol(format!("packet truncated: need {n} bytes, have {}", self.remaining()))); }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    pub fn read_u8(&mut self) -> Result<u8> { Ok(self.take(1)?[0]) }
    pub fn read_bool(&mut self) -> Result<bool> { Ok(self.read_u8()? != 0) }
    pub fn read_i32(&mut self) -> Result<i32> { let b = self.take(4)?; Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]])) }
    pub fn read_i16(&mut self) -> Result<i16> { let b = self.take(2)?; Ok(i16::from_be_bytes([b[0], b[1]])) }
    pub fn read_u16(&mut self) -> Result<u16> { let b = self.take(2)?; Ok(u16::from_be_bytes([b[0], b[1]])) }
    pub fn read_i64(&mut self) -> Result<i64> { let b = self.take(8)?; Ok(i64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])) }
    pub fn read_f32(&mut self) -> Result<f32> { let b = self.take(4)?; Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]])) }
    pub fn read_f64(&mut self) -> Result<f64> { let b = self.take(8)?; Ok(f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])) }
    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> { self.take(n) }
    pub fn read_varint(&mut self) -> Result<i32> {
        let mut result: u32 = 0;
        let mut shift = 0u32;
        loop {
            if shift >= 35 { return Err(Error::Protocol("varint too long".into())); }
            let b = self.read_u8()?;
            result |= ((b & 0x7f) as u32) << shift;
            if b & 0x80 == 0 { return Ok(result as i32); }
            shift += 7;
        }
    }
    pub fn read_varlong(&mut self) -> Result<i64> {
        let mut result: u64 = 0;
        let mut shift = 0u32;
        loop {
            if shift >= 70 { return Err(Error::Protocol("varlong too long".into())); }
            let b = self.read_u8()?;
            result |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 { return Ok(result as i64); }
            shift += 7;
        }
    }
    pub fn read_byte_array(&mut self, max: usize) -> Result<Vec<u8>> {
        let len = self.read_varint()?;
        if len < 0 || len as usize > max { return Err(Error::Protocol(format!("byte array too big: {len} > {max}"))); }
        Ok(self.read_bytes(len as usize)?.to_vec())
    }
    pub fn read_utf(&mut self, max_chars: usize) -> Result<String> {
        let len = self.read_varint()?;
        if len < 0 || len as usize > max_chars.saturating_mul(4) { return Err(Error::Protocol(format!("string too big: {len}"))); }
        let bytes = self.read_bytes(len as usize)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| Error::Protocol("invalid utf8 string".into()))
    }
    pub fn read_uuid(&mut self) -> Result<[u8; 16]> {
        let b = self.take(16)?;
        let mut out = [0u8; 16];
        out.copy_from_slice(b);
        Ok(out)
    }
}

#[derive(Default)]
pub struct Writer { buf: Vec<u8> }

impl Writer {
    pub fn new() -> Self { Self::default() }
    pub fn into_vec(self) -> Vec<u8> { self.buf }
    pub fn varint(&mut self, value: i32) {
        let mut v = value as u32;
        loop {
            if v & !0x7f == 0 { self.buf.push(v as u8); return; }
            self.buf.push(((v & 0x7f) | 0x80) as u8);
            v >>= 7;
        }
    }
    /// Signed 64-bit varint (Minecraft `writeVarLong`).
    pub fn varlong(&mut self, value: i64) {
        let mut v = value as u64;
        loop {
            if v & !0x7f == 0 { self.buf.push(v as u8); return; }
            self.buf.push(((v & 0x7f) | 0x80) as u8);
            v >>= 7;
        }
    }
    pub fn u8(&mut self, v: u8) { self.buf.push(v); }
    pub fn bool(&mut self, v: bool) { self.buf.push(if v { 1 } else { 0 }); }
    pub fn u16(&mut self, v: u16) { self.buf.extend_from_slice(&v.to_be_bytes()); }
    pub fn i32(&mut self, v: i32) { self.buf.extend_from_slice(&v.to_be_bytes()); }
    pub fn i64(&mut self, v: i64) { self.buf.extend_from_slice(&v.to_be_bytes()); }
    pub fn f32(&mut self, v: f32) { self.buf.extend_from_slice(&v.to_be_bytes()); }
    pub fn f64(&mut self, v: f64) { self.buf.extend_from_slice(&v.to_be_bytes()); }
    pub fn bytes(&mut self, b: &[u8]) { self.buf.extend_from_slice(b); }
    pub fn utf(&mut self, s: &str) { self.varint(s.len() as i32); self.buf.extend_from_slice(s.as_bytes()); }
    pub fn uuid(&mut self, u: &[u8; 16]) { self.buf.extend_from_slice(u); }
}
