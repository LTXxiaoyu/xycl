use crate::error::{Error, Result};

const MASK: u64 = (1u64 << 48) - 1;

/// Java `java.util.Random` LCG, used by the 26.4 login encryption IV derivation.
pub struct JavaRandom { seed: u64 }

impl JavaRandom {
    pub fn new(seed: i32) -> Self {
        let s = ((seed as i64 as u64) ^ 0x5DEECE66D) & MASK;
        Self { seed: s }
    }
    pub fn next_bits(&mut self, bits: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & MASK;
        (self.seed >> (48 - bits)) as u32
    }
    pub fn next_int(&mut self) -> i32 { self.next_bits(32) as i32 }
    pub fn next_bytes(&mut self, len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            let mut rnd = self.next_int();
            let n = std::cmp::min(4, len - out.len());
            for _ in 0..n { out.push((rnd & 0xff) as u8); rnd >>= 8; }
        }
        out
    }
}

/// `java.util.Arrays.hashCode(byte[])`.
pub fn arrays_hash_code(bytes: &[u8]) -> i32 {
    let mut result: i32 = 1;
    for &b in bytes { result = result.wrapping_mul(31).wrapping_add(b as i8 as i32); }
    result
}

/// Derive the (server->client, client->server) AES-CFB8 IV pair from the login signature.
pub fn iv_pair(signature: &[u8]) -> Result<([u8; 16], [u8; 16])> {
    let mut rng = JavaRandom::new(arrays_hash_code(signature));
    let a = rng.next_bytes(16);
    let b = rng.next_bytes(16);
    let mut s2c = [0u8; 16]; let mut c2s = [0u8; 16];
    s2c.copy_from_slice(&a); c2s.copy_from_slice(&b);
    if s2c.len() != 16 || c2s.len() != 16 { return Err(Error::Protocol("iv length".into())); }
    Ok((s2c, c2s))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_random_matches_reference() {
        // new Random(42).nextInt() == -1170105035
        let mut r = JavaRandom::new(42);
        assert_eq!(r.next_int(), -1170105035);
        // new Random(0).nextBytes(new byte[4]) == { 96, -76, 32, -69 } (verified with Java)
        let mut r = JavaRandom::new(0);
        assert_eq!(r.next_bytes(4), vec![96, 180, 32, 187]);
    }
    #[test]
    fn arrays_hash_matches_java() {
        assert_eq!(arrays_hash_code(&[1, 2, 3]), 30817);
    }
}
