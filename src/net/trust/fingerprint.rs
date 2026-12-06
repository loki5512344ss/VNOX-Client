use crate::util::encoding::hex;
use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

/// Accept `ab:cd:...`, upper or lower case, with optional `sha256:` prefix; return 64 lower-case hex.
pub fn normalize_fingerprint(value: &str) -> Result<String> {
    let cleaned: String = value
        .trim()
        .trim_start_matches("sha256:")
        .chars()
        .filter(|c| *c != ':' && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    if cleaned.len() != 64 || !cleaned.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("a SHA-256 fingerprint is 64 hexadecimal characters");
    }
    Ok(cleaned)
}

/// `ab cd ef ...` grouped for display (pairs separated by colons).
pub fn display_fingerprint(hex_fingerprint: &str) -> String {
    hex_fingerprint
        .as_bytes()
        .chunks(2)
        .map(|pair| String::from_utf8_lossy(pair).to_ascii_uppercase())
        .collect::<Vec<_>>()
        .join(":")
}

fn read_tlv(data: &[u8]) -> Result<(u8, usize, usize)> {
    let tag = *data.first().context("truncated DER")?;
    let first = *data.get(1).context("truncated DER")?;
    let (header, length) = if first & 0x80 == 0 {
        (2usize, first as usize)
    } else {
        let count = (first & 0x7F) as usize;
        if count == 0 || count > 4 {
            bail!("unsupported DER length");
        }
        let bytes = data.get(2..2 + count).context("truncated DER")?;
        (
            2 + count,
            bytes.iter().fold(0usize, |acc, b| (acc << 8) | *b as usize),
        )
    };
    if data.len() < header + length {
        bail!("truncated DER");
    }
    Ok((tag, header, length))
}

/// The complete SubjectPublicKeyInfo SEQUENCE of an X.509 certificate.
pub fn spki_der(cert_der: &[u8]) -> Result<&[u8]> {
    let (tag, header, length) = read_tlv(cert_der)?;
    anyhow::ensure!(tag == 0x30, "certificate is not a SEQUENCE");
    let tbs_all = &cert_der[header..header + length];
    let (tag, header, length) = read_tlv(tbs_all)?;
    anyhow::ensure!(tag == 0x30, "tbsCertificate is not a SEQUENCE");
    let mut rest = &tbs_all[header..header + length];
    // [version], serial, signature, issuer, validity, subject precede the SPKI.
    let mut skip = if rest.first() == Some(&0xA0) { 6 } else { 5 };
    while skip > 0 {
        let (_, header, length) = read_tlv(rest)?;
        rest = &rest[header + length..];
        skip -= 1;
    }
    let (tag, header, length) = read_tlv(rest)?;
    anyhow::ensure!(tag == 0x30, "SubjectPublicKeyInfo is not a SEQUENCE");
    Ok(&rest[..header + length])
}

/// Lower-case hex SHA-256 over the certificate SPKI DER.
pub fn spki_fingerprint(cert_der: &[u8]) -> Result<String> {
    Ok(hex::encode(&Sha256::digest(spki_der(cert_der)?)))
}
