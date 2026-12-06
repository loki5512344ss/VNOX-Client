//! Lowercase hexadecimal encoding and case-insensitive decoding.

use std::fmt;

/// Invalid hexadecimal input: an odd byte length or a non-hexadecimal character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HexError;

impl fmt::Display for HexError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid hexadecimal input: expected pairs of ASCII hex digits")
    }
}

impl std::error::Error for HexError {}

/// Encodes bytes as lowercase hexadecimal, with two digits per byte.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    let mut encoded = String::new();
    for byte in bytes {
        encoded.push(hex_digit(byte >> 4));
        encoded.push(hex_digit(byte & 0x0f));
    }
    encoded
}

/// Decodes pairs of ASCII hexadecimal digits, accepting either letter case.
///
/// # Errors
///
/// Returns [`HexError`] for odd byte lengths or any non-hexadecimal character,
/// including whitespace and non-ASCII characters. Empty input is valid.
pub fn decode(text: &str) -> Result<Vec<u8>, HexError> {
    let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return Err(HexError);
    }
    let mut decoded = Vec::with_capacity(pairs.len());
    for &[high, low] in pairs {
        decoded.push((decode_digit(high)? << 4) | decode_digit(low)?);
    }
    Ok(decoded)
}

fn hex_digit(value: u8) -> char {
    char::from(if value < 10 {
        b'0' + value
    } else {
        b'a' + (value - 10)
    })
}

fn decode_digit(byte: u8) -> Result<u8, HexError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(HexError),
    }
}
