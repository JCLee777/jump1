//! Pure-Rust Base64, URL, JWT, MD5, and SHA-256 codecs (zero external crypto deps).

use chrono::{Local, TimeZone, Utc};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodecMode {
    Base64,
    Url,
    Jwt,
    Hash,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodecDirection {
    Encode,
    Decode,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodecError {
    InvalidBase64,
    InvalidUtf8,
    InvalidUrlEncoding,
    InvalidJwtFormat,
    InvalidJwtJson,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum JwtExpiration {
    Valid,
    Expired,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodedJwt {
    pub header_json: String,
    pub payload_json: String,
    pub signature: String,
    pub algorithm: Option<String>,
    pub subject: Option<String>,
    pub issuer: Option<String>,
    pub issued_at: Option<String>,
    pub not_before: Option<String>,
    pub expires_at: Option<String>,
    pub expiration: Option<JwtExpiration>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HashDigest {
    pub md5: String,
    pub sha256: String,
}

/// Heuristically picks the most helpful mode/direction for pasted clipboard text.
pub fn detect_mode(input: &str) -> (CodecMode, CodecDirection) {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return (CodecMode::Base64, CodecDirection::Encode);
    }

    if decode_jwt(trimmed).is_ok() {
        return (CodecMode::Jwt, CodecDirection::Decode);
    }

    if looks_like_url_encoded(trimmed) {
        return (CodecMode::Url, CodecDirection::Decode);
    }

    if looks_like_base64_text(trimmed) {
        return (CodecMode::Base64, CodecDirection::Decode);
    }

    (CodecMode::Base64, CodecDirection::Encode)
}

fn looks_like_url_encoded(input: &str) -> bool {
    let bytes = input.as_bytes();
    let mut percent_sequences = 0usize;
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'%' && bytes[i + 1].is_ascii_hexdigit() && bytes[i + 2].is_ascii_hexdigit()
        {
            percent_sequences += 1;
            i += 3;
        } else {
            i += 1;
        }
    }
    percent_sequences >= 2
}

fn looks_like_base64_text(input: &str) -> bool {
    let compact: String = input.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    if compact.len() < 8 || compact.len() % 4 != 0 {
        return false;
    }
    if !compact
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'-' | b'_' | b'='))
    {
        return false;
    }
    let has_base64_markers =
        compact.ends_with('=') || compact.contains('+') || compact.contains('/');
    if !has_base64_markers && compact.len() < 16 {
        return false;
    }
    base64_decode_utf8(&compact).is_ok_and(|decoded| {
        !decoded.is_empty()
            && decoded
                .chars()
                .all(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
    })
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, CodecError> {
    let mut vals = Vec::with_capacity(input.len());
    let mut padding = 0usize;

    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return Err(CodecError::InvalidBase64);
        }
        let val = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(CodecError::InvalidBase64),
        };
        vals.push(val);
    }

    if padding > 2 || vals.len() % 4 == 1 {
        return Err(CodecError::InvalidBase64);
    }
    if padding > 0 && (vals.len() + padding) % 4 != 0 {
        return Err(CodecError::InvalidBase64);
    }

    let mut out = Vec::with_capacity(vals.len() * 3 / 4);
    let mut chunks = vals.chunks_exact(4);
    for chunk in &mut chunks {
        let triple = ((chunk[0] as u32) << 18)
            | ((chunk[1] as u32) << 12)
            | ((chunk[2] as u32) << 6)
            | (chunk[3] as u32);
        out.push(((triple >> 16) & 0xff) as u8);
        out.push(((triple >> 8) & 0xff) as u8);
        out.push((triple & 0xff) as u8);
    }

    let rem = chunks.remainder();
    match rem.len() {
        0 => {}
        2 => {
            let triple = ((rem[0] as u32) << 18) | ((rem[1] as u32) << 12);
            out.push(((triple >> 16) & 0xff) as u8);
        }
        3 => {
            let triple = ((rem[0] as u32) << 18) | ((rem[1] as u32) << 12) | ((rem[2] as u32) << 6);
            out.push(((triple >> 16) & 0xff) as u8);
            out.push(((triple >> 8) & 0xff) as u8);
        }
        _ => return Err(CodecError::InvalidBase64),
    }

    Ok(out)
}

pub fn base64_decode_utf8(input: &str) -> Result<String, CodecError> {
    let bytes = base64_decode(input)?;
    String::from_utf8(bytes).map_err(|_| CodecError::InvalidUtf8)
}

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push(hex_upper(byte >> 4));
            out.push(hex_upper(byte & 0x0f));
        }
    }
    out
}

pub fn url_decode(input: &str) -> Result<String, CodecError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(CodecError::InvalidUrlEncoding);
            }
            let hi = from_hex(bytes[i + 1]).ok_or(CodecError::InvalidUrlEncoding)?;
            let lo = from_hex(bytes[i + 2]).ok_or(CodecError::InvalidUrlEncoding)?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| CodecError::InvalidUtf8)
}

pub fn decode_jwt(input: &str) -> Result<DecodedJwt, CodecError> {
    let token = strip_bearer_prefix(input.trim());
    let mut parts = token.split('.');
    let Some(header_b64) = parts.next() else {
        return Err(CodecError::InvalidJwtFormat);
    };
    let Some(payload_b64) = parts.next() else {
        return Err(CodecError::InvalidJwtFormat);
    };
    let Some(signature) = parts.next() else {
        return Err(CodecError::InvalidJwtFormat);
    };
    if parts.next().is_some() || header_b64.is_empty() || payload_b64.is_empty() {
        return Err(CodecError::InvalidJwtFormat);
    }

    let header_str = base64_decode_utf8(header_b64).map_err(|_| CodecError::InvalidJwtFormat)?;
    let payload_str = base64_decode_utf8(payload_b64).map_err(|_| CodecError::InvalidJwtFormat)?;

    let header_val: Value =
        serde_json::from_str(&header_str).map_err(|_| CodecError::InvalidJwtJson)?;
    let payload_val: Value =
        serde_json::from_str(&payload_str).map_err(|_| CodecError::InvalidJwtJson)?;

    if !header_val.is_object() || !payload_val.is_object() {
        return Err(CodecError::InvalidJwtJson);
    }

    let header_json =
        serde_json::to_string_pretty(&header_val).map_err(|_| CodecError::InvalidJwtJson)?;
    let payload_json =
        serde_json::to_string_pretty(&payload_val).map_err(|_| CodecError::InvalidJwtJson)?;

    let algorithm = header_val
        .get("alg")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let subject = payload_val
        .get("sub")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let issuer = payload_val
        .get("iss")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let issued_at = payload_val
        .get("iat")
        .and_then(Value::as_i64)
        .and_then(format_unix_local);
    let not_before = payload_val
        .get("nbf")
        .and_then(Value::as_i64)
        .and_then(format_unix_local);
    let exp_ts = payload_val.get("exp").and_then(Value::as_i64);
    let expires_at = exp_ts.and_then(format_unix_local);
    let expiration = exp_ts.map(|ts| {
        if ts < Utc::now().timestamp() {
            JwtExpiration::Expired
        } else {
            JwtExpiration::Valid
        }
    });

    Ok(DecodedJwt {
        header_json,
        payload_json,
        signature: signature.to_owned(),
        algorithm,
        subject,
        issuer,
        issued_at,
        not_before,
        expires_at,
        expiration,
    })
}

fn strip_bearer_prefix(input: &str) -> &str {
    if let Some((prefix, token)) = input.split_once(' ')
        && prefix.eq_ignore_ascii_case("bearer")
    {
        token.trim()
    } else {
        input
    }
}

fn format_unix_local(ts: i64) -> Option<String> {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
}

pub fn compute_hashes(input: &str) -> HashDigest {
    let bytes = input.as_bytes();
    HashDigest {
        md5: md5_hex(bytes),
        sha256: sha256_hex(bytes),
    }
}

/// RFC 1321 MD5 message digest.
pub fn md5_hex(input: &[u8]) -> String {
    const SHIFTS: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
        0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
        0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
        0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
        0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
        0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
        0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
        0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
        0xeb86d391,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, word) in m.iter_mut().enumerate() {
            let offset = i * 4;
            *word = u32::from_le_bytes([
                chunk[offset],
                chunk[offset + 1],
                chunk[offset + 2],
                chunk[offset + 3],
            ]);
        }

        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(sum.rotate_left(SHIFTS[i]));
        }

        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut digest = [0u8; 16];
    digest[0..4].copy_from_slice(&a0.to_le_bytes());
    digest[4..8].copy_from_slice(&b0.to_le_bytes());
    digest[8..12].copy_from_slice(&c0.to_le_bytes());
    digest[12..16].copy_from_slice(&d0.to_le_bytes());
    bytes_to_hex_lower(&digest)
}

/// FIPS 180-4 SHA-256 message digest.
pub fn sha256_hex(input: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = input.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            let offset = i * 4;
            *word = u32::from_be_bytes([
                chunk[offset],
                chunk[offset + 1],
                chunk[offset + 2],
                chunk[offset + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        let delta = [a, b, c, d, e, f, g, hh];
        for (slot, add) in h.iter_mut().zip(delta) {
            *slot = slot.wrapping_add(add);
        }
    }

    let mut digest = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
    }
    bytes_to_hex_lower(&digest)
}

fn hex_upper(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'A' + (nibble - 10)) as char,
        _ => '0',
    }
}

fn from_hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn bytes_to_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip_and_urlsafe() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"Jump1"), "SnVtcDE=");
        assert_eq!(base64_decode_utf8("SnVtcDE=").unwrap(), "Jump1");
        assert_eq!(base64_decode_utf8("SnVtcDE").unwrap(), "Jump1");
        assert_eq!(base64_encode("你好".as_bytes()), "5L2g5aW9");
        assert_eq!(base64_decode_utf8("5L2g5aW9").unwrap(), "你好");
    }

    #[test]
    fn url_encode_and_decode() {
        let encoded = url_encode("https://example.com/search?q=你好 world");
        assert_eq!(
            encoded,
            "https%3A%2F%2Fexample.com%2Fsearch%3Fq%3D%E4%BD%A0%E5%A5%BD%20world"
        );
        assert_eq!(
            url_decode(&encoded).unwrap(),
            "https://example.com/search?q=你好 world"
        );
    }

    #[test]
    fn jwt_decode_and_detect() {
        let token = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIiwibmFtZSI6IkpvaG4gRG9lIiwiZXhwIjoxfQ.SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
        let decoded = decode_jwt(&format!("Bearer {token}")).unwrap();
        assert_eq!(decoded.algorithm.as_deref(), Some("HS256"));
        assert_eq!(decoded.subject.as_deref(), Some("1234567890"));
        assert_eq!(decoded.expiration, Some(JwtExpiration::Expired));
        assert_eq!(detect_mode(token), (CodecMode::Jwt, CodecDirection::Decode));
    }

    #[test]
    fn md5_and_sha256_vectors() {
        assert_eq!(md5_hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_hex(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }
}
