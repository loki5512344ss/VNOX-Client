use vnox_client::util::encoding::{base64, hex};

#[test]
fn given_public_encoding_errors_when_used_generically_then_error_and_display_are_supported() {
    fn require_error_and_display<T: std::error::Error + std::fmt::Display>() {}

    require_error_and_display::<hex::HexError>();
    require_error_and_display::<base64::Base64Error>();
}

// RFC 4648 §10, with lowercase output required by the client contract.
const HEX_VECTORS: &[(&[u8], &str, &str)] = &[
    (b"", "", ""),
    (b"f", "66", "66"),
    (b"fo", "666f", "666F"),
    (b"foo", "666f6f", "666F6F"),
    (b"foob", "666f6f62", "666F6F62"),
    (b"fooba", "666f6f6261", "666F6F6261"),
    (b"foobar", "666f6f626172", "666F6F626172"),
];

#[test]
fn given_rfc_base16_vectors_when_encoding_then_output_is_literal_lowercase() {
    for &(plain, lowercase, _) in HEX_VECTORS {
        assert_eq!(hex::encode(plain), lowercase);
    }
}

#[test]
fn given_rfc_base16_vectors_when_decoding_either_case_then_bytes_match() -> Result<(), hex::HexError>
{
    for &(plain, lowercase, uppercase) in HEX_VECTORS {
        assert_eq!(hex::decode(lowercase)?.as_slice(), plain);
        assert_eq!(hex::decode(uppercase)?.as_slice(), plain);
    }
    Ok(())
}

// RFC 4648 §8: each octet is two hexadecimal digits, most significant first.
const ALL_BYTES_HEX: &str = concat!(
    "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
    "202122232425262728292a2b2c2d2e2f303132333435363738393a3b3c3d3e3f",
    "404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f",
    "606162636465666768696a6b6c6d6e6f707172737475767778797a7b7c7d7e7f",
    "808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f",
    "a0a1a2a3a4a5a6a7a8a9aaabacadaeafb0b1b2b3b4b5b6b7b8b9babbbcbdbebf",
    "c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedf",
    "e0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff",
);

#[test]
fn given_every_octet_when_hex_encoding_then_literal_sequence_matches() {
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(hex::encode(&bytes), ALL_BYTES_HEX);
}

#[test]
fn given_every_octet_in_hex_when_decoding_then_no_byte_is_lost() -> Result<(), hex::HexError> {
    let bytes: Vec<u8> = (0..=255).collect();
    assert_eq!(hex::decode(ALL_BYTES_HEX)?, bytes);
    assert_eq!(
        hex::decode("00aAbBcCdDeEfF")?,
        [0, 170, 187, 204, 221, 238, 255]
    );
    Ok(())
}

#[test]
fn given_odd_hex_lengths_when_decoding_then_error_is_returned() {
    for input in ["0", "f", "000", "12345", "abcdef0"] {
        assert!(hex::decode(input).is_err(), "input: {input:?}");
    }
}

#[test]
fn given_non_hex_characters_when_decoding_then_error_is_returned() {
    for input in [
        "0g", "g0", "GG", "fffg", "0x00", "00 0", " 00 ", "00\n", "\t0", "0\0", "-1", "+1", "é",
        "０", "💡",
    ] {
        assert!(hex::decode(input).is_err(), "input: {input:?}");
    }
}

#[test]
fn given_rfc_base64_vectors_when_decoding_then_literal_bytes_match()
-> Result<(), base64::Base64Error> {
    // RFC 4648 §10; includes all three final quantum lengths and empty input.
    let vectors: &[(&str, &[u8])] = &[
        ("", b""),
        ("Zg==", b"f"),
        ("Zm8=", b"fo"),
        ("Zm9v", b"foo"),
        ("Zm9vYg==", b"foob"),
        ("Zm9vYmE=", b"fooba"),
        ("Zm9vYmFy", b"foobar"),
    ];
    for &(encoded, plain) in vectors {
        assert_eq!(base64::decode_standard(encoded)?.as_slice(), plain);
    }
    Ok(())
}

#[test]
fn given_binary_base64_boundaries_when_decoding_then_zero_and_high_bits_are_preserved()
-> Result<(), base64::Base64Error> {
    // RFC 4648 §4 Table 1: '+' = 62 and '/' = 63, with zero-filled pad bits.
    let vectors: &[(&str, &[u8])] = &[
        ("AA==", &[0]),
        ("AAA=", &[0, 0]),
        ("AAAA", &[0, 0, 0]),
        ("/w==", &[255]),
        ("//8=", &[255, 255]),
        ("////", &[255, 255, 255]),
        ("+/8=", &[251, 255]),
        ("gAEA", &[128, 1, 0]),
        // Additional literal illustrations from RFC 4648 §9.
        ("FPucA9l+", &[0x14, 0xfb, 0x9c, 0x03, 0xd9, 0x7e]),
        ("FPucA9k=", &[0x14, 0xfb, 0x9c, 0x03, 0xd9]),
        ("FPucAw==", &[0x14, 0xfb, 0x9c, 0x03]),
    ];
    for &(encoded, plain) in vectors {
        assert_eq!(base64::decode_standard(encoded)?.as_slice(), plain);
    }
    Ok(())
}

#[test]
fn given_all_octets_in_base64_when_decoding_then_literal_sequence_is_preserved()
-> Result<(), base64::Base64Error> {
    // Independent fixture for octets 0..255, using RFC 4648 §4 bit ordering.
    let encoded = concat!(
        "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4v",
        "MDEyMzQ1Njc4OTo7PD0+P0BBQkNERUZHSElKS0xNTk9QUVJTVFVWV1hZWltcXV5f",
        "YGFiY2RlZmdoaWprbG1ub3BxcnN0dXZ3eHl6e3x9fn+AgYKDhIWGh4iJiouMjY6P",
        "kJGSk5SVlpeYmZqbnJ2en6ChoqOkpaanqKmqq6ytrq+wsbKztLW2t7i5uru8vb6/",
        "wMHCw8TFxsfIycrLzM3Oz9DR0tPU1dbX2Nna29zd3t/g4eLj5OXm5+jp6uvs7e7v",
        "8PHy8/T19vf4+fr7/P3+/w==",
    );
    let expected: Vec<u8> = (0..=255).collect();
    assert_eq!(base64::decode_standard(encoded)?, expected);
    Ok(())
}

#[test]
fn given_incomplete_base64_quanta_when_decoding_then_missing_padding_is_rejected() {
    for input in [
        "A", "AA", "AAA", "Zg", "Zg=", "Zm8", "Zm9vY", "Zm9vYg", "Zm9vYg=",
    ] {
        assert!(base64::decode_standard(input).is_err(), "input: {input:?}");
    }
}

#[test]
fn given_incorrect_base64_padding_when_decoding_then_error_is_returned() {
    for input in [
        "=AAA", "A=AA", "AA=A", "A===", "====", "Z===", "Zg===", "Zg======", "Zm8==", "Zm9v=",
        "Zm9v====", "Zg==AAAA", "Zm8=AAAA", "Zg==Zg==",
    ] {
        assert!(base64::decode_standard(input).is_err(), "input: {input:?}");
    }
}

#[test]
fn given_whitespace_in_base64_when_decoding_then_no_trimming_or_skipping_occurs() {
    for input in [
        " ",
        "\n",
        " Zg==",
        "Zg== ",
        "Zg==\r\n",
        "Z g==",
        "Z\tg==",
        "Zg\n==",
        "Zm9v\r\nYmFy",
        "Zg==    ",
        "Zg==\u{a0}",
    ] {
        assert!(base64::decode_standard(input).is_err(), "input: {input:?}");
    }
}

#[test]
fn given_nonstandard_base64_characters_when_decoding_then_error_is_returned() {
    for input in [
        "-w==", "_w==", "AA-A", "AA_A", "AA!A", "AA\0A", "éAA", "💡", "ＡAAA",
    ] {
        assert!(base64::decode_standard(input).is_err(), "input: {input:?}");
    }
}

#[test]
fn given_nonzero_base64_pad_bits_when_decoding_then_noncanonical_aliases_are_rejected() {
    // §3.5 permits rejecting aliases; the task's strict contract requires it.
    // 'h'..'v' differ from 'g' only in its four unused bits for "f".
    for input in [
        "Zh==", "Zi==", "Zj==", "Zk==", "Zl==", "Zm==", "Zn==", "Zo==", "Zp==", "Zq==", "Zr==",
        "Zs==", "Zt==", "Zu==", "Zv==",
        // '9', '+', '/' differ from '8' in the two unused bits for "fo".
        "Zm9=", "Zm+=", "Zm/=", "AB==", "AAB=", "/x==", "//9=",
        // The same constraints apply after a complete quantum.
        "Zm9vZh==", "Zm9vZm9=",
    ] {
        assert!(base64::decode_standard(input).is_err(), "input: {input:?}");
    }
}
