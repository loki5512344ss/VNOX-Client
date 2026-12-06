//! LNEx v2 authenticated UDP voice. Credentials arrive only over encrypted control.
use crate::proto::wire::VoiceFrame;
use anyhow::{Result, bail};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, Payload},
};
use prost::Message;

pub const HEADER_SIZE: usize = 28;
pub const MAX_DATAGRAM: usize = 1472;

/// Stable UI channel key; the wire carries the original string channel identifier.
pub fn channel_key(id: &str) -> u64 {
    id.bytes().fold(5381u64, |value, byte| {
        value.wrapping_mul(33).wrapping_add(u64::from(byte))
    })
}

#[derive(Clone)]
pub struct Credentials {
    pub route_id: [u8; 16],
    pub c2s_key: [u8; 32],
    pub s2c_key: [u8; 32],
    pub channel_id: String,
}
impl TryFrom<crate::proto::wire::VoiceSession> for Credentials {
    type Error = anyhow::Error;
    fn try_from(value: crate::proto::wire::VoiceSession) -> Result<Self> {
        if value.channel_id.is_empty() {
            bail!("empty voice channel");
        }
        Ok(Self {
            route_id: value
                .route_id
                .try_into()
                .map_err(|_| anyhow::anyhow!("invalid voice route"))?,
            c2s_key: value
                .c2s_key
                .try_into()
                .map_err(|_| anyhow::anyhow!("invalid voice key"))?,
            s2c_key: value
                .s2c_key
                .try_into()
                .map_err(|_| anyhow::anyhow!("invalid voice key"))?,
            channel_id: value.channel_id,
        })
    }
}
fn nonce(sequence: u64) -> [u8; 12] {
    let mut nonce = [0; 12];
    nonce[4..].copy_from_slice(&sequence.to_be_bytes());
    nonce
}
pub fn encode(
    credentials: &Credentials,
    sequence: u64,
    voice_seq: u32,
    timestamp: u32,
    opus: &[u8],
) -> Result<Vec<u8>> {
    if sequence == u64::MAX {
        bail!("voice sequence exhausted; rejoin required");
    }
    let frame = VoiceFrame {
        voice_seq,
        timestamp,
        channel_id: credentials.channel_id.clone(),
        sender_session_id: String::new(),
        sender_user_id: String::new(),
        opus: opus.to_vec(),
    };
    let plain = frame.encode_to_vec();
    if HEADER_SIZE + plain.len() + 16 > MAX_DATAGRAM {
        bail!("voice datagram too large");
    }
    let mut header = [0u8; HEADER_SIZE];
    header[..2].copy_from_slice(&0x0010u16.to_be_bytes());
    header[2..4].copy_from_slice(&1u16.to_be_bytes());
    header[4..20].copy_from_slice(&credentials.route_id);
    header[20..].copy_from_slice(&sequence.to_be_bytes());
    let cipher = ChaCha20Poly1305::new((&credentials.c2s_key).into());
    let nonce = nonce(sequence);
    let encrypted = cipher
        .encrypt(
            (&nonce).into(),
            Payload {
                msg: &plain,
                aad: &header,
            },
        )
        .map_err(|_| anyhow::anyhow!("voice encryption failed"))?;
    Ok([header.as_slice(), encrypted.as_slice()].concat())
}
pub fn decode(credentials: &Credentials, data: &[u8]) -> Result<(u64, VoiceFrame)> {
    if data.len() < HEADER_SIZE + 16 || data.len() > MAX_DATAGRAM {
        bail!("invalid voice datagram size");
    }
    if data[..2] != 0x0010u16.to_be_bytes()
        || data[2..4] != 1u16.to_be_bytes()
        || data[4..20] != credentials.route_id
    {
        bail!("invalid voice datagram header");
    }
    let sequence = u64::from_be_bytes(data[20..28].try_into()?);
    let nonce = nonce(sequence);
    let cipher = ChaCha20Poly1305::new((&credentials.s2c_key).into());
    let plain = cipher
        .decrypt(
            (&nonce).into(),
            Payload {
                msg: &data[HEADER_SIZE..],
                aad: &data[..HEADER_SIZE],
            },
        )
        .map_err(|_| anyhow::anyhow!("voice authentication failed"))?;
    let frame = VoiceFrame::decode(plain.as_slice())?;
    if frame.channel_id != credentials.channel_id
        || (!frame.opus.is_empty()
            && (frame.sender_session_id.is_empty() || frame.sender_user_id.is_empty()))
    {
        bail!("invalid authenticated voice attribution");
    }
    Ok((sequence, frame))
}
#[derive(Default)]
pub struct ReplayWindow {
    highest: Option<u64>,
    bitmap: u128,
}
impl ReplayWindow {
    /// Call only after authentication and channel validation.
    pub fn accept(&mut self, sequence: u64) -> bool {
        let Some(highest) = self.highest else {
            self.highest = Some(sequence);
            self.bitmap = 1;
            return true;
        };
        if sequence > highest {
            let distance = sequence - highest;
            self.bitmap = if distance >= 128 {
                1
            } else {
                (self.bitmap << distance) | 1
            };
            self.highest = Some(sequence);
            true
        } else {
            let distance = highest - sequence;
            if distance >= 128 || self.bitmap & (1u128 << distance) != 0 {
                return false;
            }
            self.bitmap |= 1u128 << distance;
            true
        }
    }
}
#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__voice__mod__tests.rs"
    ));
}
