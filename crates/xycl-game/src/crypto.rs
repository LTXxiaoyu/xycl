use crate::error::{Error, Result};
use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes128;
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand_core::OsRng;
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};

/// Streaming AES-128-CFB8 with an 8-bit feedback shift register (same construction
/// Java's Cipher "AES/CFB8/NoPadding" uses), implemented over AES-128 block encryption.
struct Cfb8Core { aes: Aes128, iv: [u8; 16], encrypting: bool }

impl Cfb8Core {
    fn new(key: &[u8; 16], iv: &[u8; 16], encrypting: bool) -> Self {
        Self { aes: Aes128::new(GenericArray::from_slice(key)), iv: *iv, encrypting }
    }
    fn apply(&mut self, data: &mut [u8]) {
        for b in data.iter_mut() {
            let mut block = GenericArray::<u8, aes::cipher::consts::U16>::clone_from_slice(&self.iv);
            self.aes.encrypt_block(&mut block);
            let input = *b;
            let out = input ^ block[0];
            self.iv.copy_within(1..16, 0);
            self.iv[15] = if self.encrypting { out } else { input };
            *b = out;
        }
    }
}

pub struct AesCfb8Encryptor(Cfb8Core);
pub struct AesCfb8Decryptor(Cfb8Core);
impl AesCfb8Encryptor { pub fn apply_keystream(&mut self, data: &mut [u8]) { self.0.apply(data) } }
impl AesCfb8Decryptor { pub fn apply_keystream(&mut self, data: &mut [u8]) { self.0.apply(data) } }

pub const PROTOCOL_VERSION: i32 = 778;

const X25519_SPKI_PREFIX: [u8; 12] = [0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x6e, 0x03, 0x21, 0x00];
const HKDF_SALT_CONSTANTS: [i64; 3] = [3195254534265565831, 8302438179253405948, 6794457759077931664];
const BASE32HEX: &[u8; 32] = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";

fn parse_x25519_spki(spki: &[u8]) -> Result<[u8; 32]> {
    if spki.len() != 44 || spki[..12] != X25519_SPKI_PREFIX {
        return Err(Error::Protocol(format!("unexpected X25519 public key encoding ({} bytes)", spki.len())));
    }
    let mut raw = [0u8; 32];
    raw.copy_from_slice(&spki[12..]);
    Ok(raw)
}

fn hkdf_expand(hk: &Hkdf<Sha256>, info: &str, len: usize) -> Result<Vec<u8>> {
    let mut out = vec![0u8; len];
    hk.expand(info.as_bytes(), &mut out).map_err(|_| Error::Protocol("hkdf expand failed".into()))?;
    Ok(out)
}

pub struct KeyExchange {
    pub client_spki: Vec<u8>,
    pub server_spki: Vec<u8>,
    pub server_name: String,
    pub client_name: String,
    pub salt: i64,
    pub should_authenticate: bool,
    pub a_to_b: [u8; 16],
    pub b_to_a: [u8; 16],
    auth_key: [u8; 32],
    verify_key: [u8; 32],
}

impl KeyExchange {
    /// Client side (side B) exchange against the server's X.509 X25519 key.
    pub fn client(client_name: &str, server_name: &str, salt: i64, server_spki: &[u8], should_authenticate: bool) -> Result<Self> {
        let server_raw = parse_x25519_spki(server_spki)?;
        let server_public = PublicKey::from(server_raw);
        let secret = StaticSecret::random_from_rng(OsRng);
        let client_public = PublicKey::from(&secret);
        let shared = secret.diffie_hellman(&server_public);
        if !shared.was_contributory() { return Err(Error::Protocol("x25519 exchange produced low-order shared secret".into())); }
        let mut salt_input = Vec::with_capacity(32);
        salt_input.extend_from_slice(&salt.to_be_bytes());
        for c in HKDF_SALT_CONSTANTS { salt_input.extend_from_slice(&c.to_be_bytes()); }
        let hk = Hkdf::<Sha256>::new(Some(&salt_input), shared.as_bytes());
        let a = server_name;
        let b = client_name;
        let k_ab = hkdf_expand(&hk, &format!("a_to_b;a={a};b={b};protocol={PROTOCOL_VERSION}"), 16)?;
        let k_ba = hkdf_expand(&hk, &format!("b_to_a;a={a};b={b};protocol={PROTOCOL_VERSION}"), 16)?;
        let auth = hkdf_expand(&hk, &format!("authenticate;a={a};b={b}"), 32)?;
        let verify = hkdf_expand(&hk, &format!("verify;a={a};b={b}"), 32)?;
        let mut client_spki = Vec::with_capacity(44);
        client_spki.extend_from_slice(&X25519_SPKI_PREFIX);
        client_spki.extend_from_slice(client_public.as_bytes());
        let mut a_to_b = [0u8; 16]; let mut b_to_a = [0u8; 16];
        a_to_b.copy_from_slice(&k_ab); b_to_a.copy_from_slice(&k_ba);
        let mut auth_key = [0u8; 32]; let mut verify_key = [0u8; 32];
        auth_key.copy_from_slice(&auth); verify_key.copy_from_slice(&verify);
        Ok(Self {
            client_spki, server_spki: server_spki.to_vec(), server_name: server_name.to_string(),
            client_name: client_name.to_string(), salt, should_authenticate, a_to_b, b_to_a, auth_key, verify_key,
        })
    }

    fn hmac(&self, key: &[u8; 32]) -> Result<Hmac<Sha256>> {
        <Hmac<Sha256> as Mac>::new_from_slice(key).map_err(|_| Error::Protocol("invalid hmac key".into()))
    }

    /// 32-byte signature carried by ServerboundKeyPacket (integrity proof).
    pub fn integrity_digest(&self) -> Result<[u8; 32]> {
        let mut mac = self.hmac(&self.verify_key)?;
        mac.update(&PROTOCOL_VERSION.to_be_bytes());
        mac.update(&[0x2B]);
        mac.update(&self.salt.to_be_bytes());
        mac.update(&[0x2B]);
        mac.update(&[if self.should_authenticate { 1 } else { 2 }]);
        mac.update(&[0x2B]);
        mac.update(self.server_name.as_bytes());
        mac.update(&[0x2B]);
        mac.update(&self.server_spki);
        mac.update(&[0x2B]);
        mac.update(self.client_name.as_bytes());
        mac.update(&[0x2B]);
        mac.update(&self.client_spki);
        let out = mac.finalize().into_bytes();
        let mut sig = [0u8; 32];
        sig.copy_from_slice(&out);
        Ok(sig)
    }

    /// 40-char base32hex digest passed to Mojang sessionserver joinServer.
    pub fn join_server_digest(&self) -> Result<String> {
        let mut mac = self.hmac(&self.auth_key)?;
        mac.update(&self.server_spki);
        mac.update(&[0x2B]);
        mac.update(&self.client_spki);
        let out = mac.finalize().into_bytes();
        Ok(base32hex(&out[..25]))
    }
}

fn base32hex(input: &[u8]) -> String {
    let mut out = String::new();
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for &b in input {
        buffer = (buffer << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(BASE32HEX[((buffer >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 { out.push(BASE32HEX[((buffer << (5 - bits)) & 0x1f) as usize] as char); }
    out
}

pub fn new_encryptor(key: &[u8; 16], iv: &[u8; 16]) -> AesCfb8Encryptor {
    AesCfb8Encryptor(Cfb8Core::new(key, iv, true))
}

pub fn new_decryptor(key: &[u8; 16], iv: &[u8; 16]) -> AesCfb8Decryptor {
    AesCfb8Decryptor(Cfb8Core::new(key, iv, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use x25519_dalek::PublicKey;
    use rand_core::OsRng;

    fn server_spki() -> (StaticSecret, Vec<u8>) {
        let secret = StaticSecret::random_from_rng(OsRng);
        let public = PublicKey::from(&secret);
        let mut spki = Vec::new(); spki.extend_from_slice(&X25519_SPKI_PREFIX); spki.extend_from_slice(public.as_bytes());
        (secret, spki)
    }

    #[test]
    fn spki_prefix_and_exchange() {
        let (_s, spki) = server_spki();
        assert_eq!(spki.len(), 44);
        let kx = KeyExchange::client("Steve", "server", 12345, &spki, true).unwrap();
        assert_eq!(kx.client_spki.len(), 44);
        assert_eq!(kx.join_server_digest().unwrap().len(), 40);
        assert_eq!(kx.integrity_digest().unwrap().len(), 32);
    }

    #[test]
    fn base32hex_known() {
        // RFC 4648 base32hex test vector: "foobar" -> CPNMUOJ1E8======
        assert_eq!(base32hex(b"foobar"), "CPNMUOJ1E8");
    }

    #[test]
    fn cfb8_roundtrip() {
        let key = [7u8; 16]; let iv = [9u8; 16];
        let mut enc = super::new_encryptor(&key, &iv);
        let mut dec = super::new_decryptor(&key, &iv);
        let mut a = b"hello world, streaming cfb8".to_vec(); let orig = a.clone();
        enc.apply_keystream(&mut a[..11]); enc.apply_keystream(&mut a[11..]);
        dec.apply_keystream(&mut a[..3]); dec.apply_keystream(&mut a[3..]);
        assert_eq!(a, orig);
    }
}
