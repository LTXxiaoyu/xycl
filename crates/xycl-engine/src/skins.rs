//! Helpers for player skin textures announced in the tab list "textures" property.

/// Decode a base64 string (standard alphabet, padding optional).
pub fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
    }

/// Extract the SKIN texture URL from a decoded textures property JSON.
pub fn skin_url_from_json(json: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let skin = value.get("textures")?.get("SKIN")?;
    let url = skin.get("url")?.as_str()?;
    if url.starts_with("http://") || url.starts_with("https://") { Some(url.to_string()) } else { None }
}

/// True when the skin JSON marks the slim (3px arm) model.
pub fn is_slim_json(json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("textures")?.get("SKIN")?.get("metadata")?.get("model")?.as_str().map(|s| s == "slim"))
        .unwrap_or(false)
}

/// Parse the base64 textures property into the skin URL.
pub fn skin_url_from_property(property: &str) -> Option<String> {
    let bytes = decode_base64(property)?;
    let json = String::from_utf8(bytes).ok()?;
    skin_url_from_json(&json)
}

/// Parse a textures property into (skin URL, slim model flag).
pub fn skin_from_property(property: &str) -> Option<(String, bool)> {
    let bytes = decode_base64(property)?;
    let json = String::from_utf8(bytes).ok()?;
    Some((skin_url_from_json(&json)?, is_slim_json(&json)))
}

#[cfg(feature = "online")]
pub fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    use std::io::Read as _;
    let resp = ureq::get(url).timeout(std::time::Duration::from_secs(15)).call().map_err(|e| format!("skin request failed: {e}"))?;
    if resp.status() != 200 { return Err(format!("skin HTTP {}", resp.status())); }
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut resp.into_reader().take(512 * 1024), &mut bytes).map_err(|e| format!("skin read failed: {e}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64_and_extracts_skin_url() {
        let json = r#"{"textures":{"SKIN":{"url":"http://textures.minecraft.net/texture/abc","metadata":{"model":"slim"}}}}"#;
        let b64 = base64_encode(json.as_bytes());
        assert_eq!(skin_url_from_property(&b64).as_deref(), Some("http://textures.minecraft.net/texture/abc"));
        assert!(is_slim_json(json));
        assert_eq!(decode_base64("Zm9vYmFy").unwrap(), b"foobar".to_vec());
        assert!(skin_url_from_property("not base64!!").is_none());
    }

    fn base64_encode(data: &[u8]) -> String {
        const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in data.chunks(3) {
            let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
            out.push(TABLE[(b[0] >> 2) as usize] as char);
            out.push(TABLE[(((b[0] & 3) << 4) | (b[1] >> 4)) as usize] as char);
            if chunk.len() > 1 { out.push(TABLE[(((b[1] & 15) << 2) | (b[2] >> 6)) as usize] as char); }
            if chunk.len() > 2 { out.push(TABLE[(b[2] & 63) as usize] as char); }
        }
        out
    }
}