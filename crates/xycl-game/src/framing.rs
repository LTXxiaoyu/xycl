use crate::crypto::{new_decryptor, new_encryptor, AesCfb8Decryptor, AesCfb8Encryptor};
use crate::error::{Error, Result};
use crate::io::{Reader, Writer};
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

pub const MAX_FRAME: usize = 8 * 1024 * 1024;

pub struct Connection {
    stream: TcpStream,
    inbuf: Vec<u8>,
    in_decrypt: Option<AesCfb8Decryptor>,
    out_encrypt: Option<AesCfb8Encryptor>,
    in_threshold: Option<usize>,
    out_threshold: Option<usize>,
}

impl Connection {
    pub fn new(stream: TcpStream) -> Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(Duration::from_millis(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(15)))?;
        Ok(Self {
            stream, inbuf: Vec::with_capacity(4096), in_decrypt: None, out_encrypt: None,
            in_threshold: None, out_threshold: None,
        })
    }

    pub fn enable_inbound_encryption(&mut self, key: [u8; 16], iv: [u8; 16]) {
        self.in_decrypt = Some(new_decryptor(&key, &iv));
    }
    pub fn enable_outbound_encryption(&mut self, key: [u8; 16], iv: [u8; 16]) {
        self.out_encrypt = Some(new_encryptor(&key, &iv));
    }
    pub fn enable_inbound_compression(&mut self, threshold: i32) {
        self.in_threshold = if threshold >= 0 { Some(threshold as usize) } else { None };
    }
    pub fn enable_outbound_compression(&mut self, threshold: i32) {
        self.out_threshold = if threshold >= 0 { Some(threshold as usize) } else { None };
    }
    pub fn compression_enabled(&self) -> bool { self.out_threshold.is_some() }

    pub fn send_packet(&mut self, id: i32, body: &[u8]) -> Result<()> {
        let mut w = Writer::new();
        w.varint(id);
        w.bytes(body);
        let payload = w.into_vec();
        let frame_data = match self.out_threshold {
            None => payload,
            Some(threshold) => {
                if payload.len() >= threshold {
                    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
                    enc.write_all(&payload)?;
                    let compressed = enc.finish()?;
                    let mut w = Writer::new();
                    w.varint(payload.len() as i32);
                    w.bytes(&compressed);
                    w.into_vec()
                } else {
                    let mut w = Writer::new();
                    w.varint(0);
                    w.bytes(&payload);
                    w.into_vec()
                }
            }
        };
        let mut frame = Writer::new();
        frame.varint(frame_data.len() as i32);
        frame.bytes(&frame_data);
        let mut bytes = frame.into_vec();
        if let Some(enc) = &mut self.out_encrypt { enc.apply_keystream(&mut bytes); }
        self.stream.write_all(&bytes)?;
        self.stream.flush()?;
        Ok(())
    }

    /// Non-blocking-ish read: returns Ok(None) when no complete packet is buffered yet.
    pub fn try_read_packet(&mut self) -> Result<Option<(i32, Vec<u8>)>> {
        if let Some(p) = self.parse_buffered()? { return Ok(Some(p)); }
        let mut tmp = [0u8; 16384];
        loop {
            match self.stream.read(&mut tmp) {
                Ok(0) => return Err(Error::Protocol("connection closed by server".into())),
                Ok(n) => {
                    if let Some(dec) = &mut self.in_decrypt { dec.apply_keystream(&mut tmp[..n]); }
                    self.inbuf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = self.parse_buffered()? { return Ok(Some(p)); }
                }
                Err(e) if read_retryable(&e) => return Ok(None),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }

    fn parse_buffered(&mut self) -> Result<Option<(i32, Vec<u8>)>> {
        let (len, hdr) = match varint_prefix(&self.inbuf, 3)? {
            Some(v) => v,
            None => return Ok(None),
        };
        if len <= 0 || len as usize > MAX_FRAME { return Err(Error::Protocol(format!("invalid frame length {len}"))); }
        let total = hdr + len as usize;
        if self.inbuf.len() < total { return Ok(None); }
        let frame: Vec<u8> = self.inbuf[hdr..total].to_vec();
        self.inbuf.drain(..total);
        let payload = if self.in_threshold.is_some() { decompress_frame(&frame)? } else { frame };
        let mut r = Reader::new(&payload);
        let id = r.read_varint()?;
        let body = r.rest().to_vec();
        Ok(Some((id, body)))
    }
}

fn varint_prefix(buf: &[u8], max_bytes: usize) -> Result<Option<(i32, usize)>> {
    let mut result: u32 = 0;
    let mut shift = 0u32;
    for i in 0..std::cmp::min(buf.len(), max_bytes) {
        let b = buf[i];
        result |= ((b & 0x7f) as u32) << shift;
        if b & 0x80 == 0 { return Ok(Some((result as i32, i + 1))); }
        shift += 7;
    }
    if buf.len() >= max_bytes && (buf[max_bytes - 1] & 0x80) != 0 {
        return Err(Error::Protocol("frame length varint is too long".into()));
    }
    Ok(None)
}

fn decompress_frame(frame: &[u8]) -> Result<Vec<u8>> {
    let mut r = Reader::new(frame);
    let declared = r.read_varint()?;
    let rest = r.rest();
    if declared == 0 { return Ok(rest.to_vec()); }
    if declared < 0 || declared as usize > MAX_FRAME { return Err(Error::Protocol(format!("invalid uncompressed length {declared}"))); }
    let mut dec = ZlibDecoder::new(rest);
    let mut out = Vec::with_capacity(declared as usize);
    dec.read_to_end(&mut out)?;
    if out.len() != declared as usize {
        return Err(Error::Protocol(format!("decompressed length mismatch: declared {declared}, actual {}", out.len())));
    }
    Ok(out)
}

/// A blocking socket with SO_RCVTIMEO reports a read timeout as WouldBlock/TimedOut on
/// Unix and usually WSAETIMEDOUT on Windows, but Windows may also surface
/// ERROR_IO_PENDING (997) or WSAEINPROGRESS (10036) while the overlapped read is still
/// pending. None of these are fatal; the next poll picks up whatever arrived.
fn read_retryable(e: &std::io::Error) -> bool {
    matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)
        || matches!(e.raw_os_error(), Some(997) | Some(10036))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn varint_prefix_partial() {
        let mut b = Writer::new(); b.varint(300); let bytes = b.into_vec();
        assert_eq!(varint_prefix(&bytes[..1], 3).unwrap(), None);
        assert_eq!(varint_prefix(&bytes, 3).unwrap(), Some((300, bytes.len())));
    }

    #[test]
    fn pending_overlapped_read_is_retryable() {
        assert!(read_retryable(&std::io::Error::from_raw_os_error(997)));
        assert!(read_retryable(&std::io::Error::from_raw_os_error(10036)));
        assert!(read_retryable(&std::io::Error::from(std::io::ErrorKind::WouldBlock)));
        assert!(!read_retryable(&std::io::Error::from(std::io::ErrorKind::ConnectionReset)));
    }
}
