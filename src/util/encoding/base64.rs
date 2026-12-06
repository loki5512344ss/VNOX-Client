//! Strict decoding of canonical padded RFC 4648 standard Base64.

use std::fmt;

/// Invalid standard Base64, including incorrect padding or nonzero pad bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base64Error;

impl fmt::Display for Base64Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid base64 input: expected canonical padded RFC 4648 encoding")
    }
}

impl std::error::Error for Base64Error {}

/// Decodes the RFC 4648 standard alphabet (`A-Z`, `a-z`, `0-9`, `+`, `/`).
///
/// Empty input and complete unpadded four-character quanta are valid. A final
/// partial quantum must use exactly the required `=` padding and zero pad bits.
///
/// # Errors
///
/// Returns [`Base64Error`] for lengths not divisible by four, non-alphabet
/// characters (including whitespace), misplaced or excessive padding, nonzero
/// pad bits, or any data following a padded quantum.
pub fn decode_standard(text: &str) -> Result<Vec<u8>, Base64Error> {
    let (quanta, remainder) = text.as_bytes().as_chunks::<4>();
    if !remainder.is_empty() {
        return Err(Base64Error);
    }
    // Dividing before multiplying bounds capacity by the input byte length.
    let mut decoded = Vec::with_capacity(quanta.len() * 3);
    for (index, &[a, b, c, d]) in quanta.iter().enumerate() {
        let a = decode_digit(a)?;
        let b = decode_digit(b)?;
        if c == b'=' || d == b'=' {
            if index + 1 != quanta.len() {
                return Err(Base64Error);
            }
            if c == b'=' {
                if d != b'=' || b & 0x0f != 0 {
                    return Err(Base64Error);
                }
                decoded.push((a << 2) | (b >> 4));
            } else {
                let c = decode_digit(c)?;
                if c & 0x03 != 0 {
                    return Err(Base64Error);
                }
                decoded.extend([(a << 2) | (b >> 4), (b << 4) | (c >> 2)]);
            }
        } else {
            let c = decode_digit(c)?;
            let d = decode_digit(d)?;
            decoded.extend([(a << 2) | (b >> 4), (b << 4) | (c >> 2), (c << 6) | d]);
        }
    }
    Ok(decoded)
}

fn decode_digit(byte: u8) -> Result<u8, Base64Error> {
    match byte {
        b'A'..=b'Z' => Ok(byte - b'A'),
        b'a'..=b'z' => Ok(byte - b'a' + 26),
        b'0'..=b'9' => Ok(byte - b'0' + 52),
        b'+' => Ok(62),
        b'/' => Ok(63),
        _ => Err(Base64Error),
    }
}
