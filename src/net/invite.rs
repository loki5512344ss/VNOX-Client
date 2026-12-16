//! Embedded Central invite-based enrollment (pre-auth).
//!
//! Contract: `docs/02-protocol/embedded-central.md`. A one-time 32-char hex invite code
//! replaces the external Hub browser flow on nodes running embedded Central: the client
//! sends `InviteBind` (0x0256) on a fresh TLS connection before HELLO/AUTH and receives
//! `InviteResult` (0x0257) with an account id and a fresh Central account proof, which is
//! then used as the admission proof for the normal AUTH. External-Hub admission stays the
//! default; invite mode is only offered when the node advertises `embedded_central`.
use crate::crypto::identity::Identity;
use crate::net::trust::TrustStore;
use crate::proto::payloads::{ErrorPayload, PID_ERROR, PID_INVITE_BIND, PID_INVITE_RESULT};
use crate::proto::{framing, v5, wire};
use crate::util::encoding::hex;
use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Invite codes are 32 ASCII hex characters (SHA-256-sized, shown once by the admin).
pub const INVITE_CODE_LEN: usize = 32;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Normalize and validate a user-entered invite code: trimmed, lower-cased, 32 hex chars.
pub fn normalize_code(input: &str) -> Result<String> {
    let code = input.trim().to_ascii_lowercase();
    ensure!(
        code.len() == INVITE_CODE_LEN && code.bytes().all(|b| b.is_ascii_hexdigit()),
        "invite code must be {INVITE_CODE_LEN} hex characters"
    );
    Ok(code)
}

/// User-facing classification of a rejected `InviteBind`. The UI maps these to translations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InviteFailure {
    /// The node does not run embedded Central; use the external Hub flow instead.
    NotEnabled,
    /// The code is malformed.
    InvalidCode,
    /// Single-use code already consumed.
    Used,
    /// The code TTL (600 s) has elapsed.
    Expired,
    /// Too many failed binds on this connection.
    RateLimited,
    /// Any other rejection; the node message is preserved.
    Other(String),
}

impl InviteFailure {
    /// Classify a gateway `Phase1Error` (or generic `Error`) by code and message text.
    pub fn classify(code: i32, message: &str) -> Self {
        let lower = message.to_ascii_lowercase();
        if lower.contains("not enabled") {
            return Self::NotEnabled;
        }
        if wire::Phase1ErrorCode::try_from(code) == Ok(wire::Phase1ErrorCode::RateLimited)
            || lower.contains("rate")
        {
            return Self::RateLimited;
        }
        if lower.contains("expired") {
            return Self::Expired;
        }
        if lower.contains("used") {
            return Self::Used;
        }
        if lower.contains("invalid") {
            return Self::InvalidCode;
        }
        Self::Other(message.to_string())
    }
}

/// A bind rejected by the node; downcast the error chain to recover the classification.
#[derive(Debug)]
pub struct InviteRejected(pub InviteFailure);
impl std::fmt::Display for InviteRejected {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "invite rejected: {:?}", self.0)
    }
}
impl std::error::Error for InviteRejected {}

/// Everything that can go wrong during an invite bind, structured for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InviteError {
    /// The node answered InviteResult with an error outcome.
    Rejected(InviteFailure),
    /// Transport, framing or proof-shape failure before a verdict was reached.
    Transport(String),
}

/// A successful bind: the new account id plus the Central account proof for AUTH.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteOutcome {
    pub account_id: String,
    pub account_proof: Vec<u8>,
}

/// Central account proof envelope: hex-encoded claims JSON plus hex-encoded issuer signature.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProofEnvelope {
    pub claims: String,
    pub signature: String,
}

/// Parse the account proof envelope shape. Issuer trust is decided only by the gateway.
pub fn parse_proof_envelope(proof: &[u8]) -> Result<ProofEnvelope> {
    ensure!(
        !proof.is_empty() && proof.len() <= 8192,
        "invalid account proof size"
    );
    let envelope: ProofEnvelope = serde_json::from_slice(proof).context("invalid account proof")?;
    ensure!(
        hex::decode(&envelope.claims).is_ok() && hex::decode(&envelope.signature).is_ok(),
        "account proof fields must be hex encoded"
    );
    Ok(envelope)
}

/// Decode an `InviteResult` payload into either an outcome or a classified failure.
pub fn handle_invite_result(
    payload: &[u8],
) -> Result<std::result::Result<InviteOutcome, InviteFailure>> {
    let result: wire::InviteResult = wire::decode(payload)?;
    match result.outcome {
        Some(wire::invite_result::Outcome::Result(reply)) => {
            ensure!(
                !reply.account_id.is_empty(),
                "invite reply without account id"
            );
            parse_proof_envelope(&reply.account_proof)
                .map_err(|e| anyhow!("invalid account proof in invite reply: {e}"))?;
            Ok(Ok(InviteOutcome {
                account_id: reply.account_id,
                account_proof: reply.account_proof,
            }))
        }
        Some(wire::invite_result::Outcome::Error(error)) => {
            Ok(Err(InviteFailure::classify(error.code, &error.message)))
        }
        None => Err(anyhow!("InviteResult without outcome")),
    }
}

/// Send `InviteBind` on an established TLS stream (pre-auth) and await `InviteResult`.
pub async fn bind(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    identity: &Identity,
    code: &str,
    seq: &mut u32,
) -> Result<InviteOutcome> {
    let code = normalize_code(code)?;
    let key = identity
        .verifying_key()
        .ok_or_else(|| anyhow!("local identity has no public key"))?;
    let request = wire::InviteBind {
        code,
        device_public_key: key.to_bytes().to_vec(),
    };
    framing::write(stream, PID_INVITE_BIND, seq, &wire::encode(&request)?).await?;
    let packet = framing::read(stream).await?;
    match packet.packet_id {
        PID_INVITE_RESULT => match handle_invite_result(&packet.payload)? {
            Ok(outcome) => {
                crate::net::handshake::validate_supplied_proof(identity, &outcome.account_proof)
                    .map_err(|_| {
                        InviteRejected(InviteFailure::Other(
                            "account proof does not match this device".into(),
                        ))
                    })?;
                Ok(outcome)
            }
            Err(rejected) => Err(InviteRejected(rejected).into()),
        },
        PID_ERROR => {
            let error: ErrorPayload = wire::decode(&packet.payload)?;
            let code = v5::codes::error_code_or_internal(error.code as i32);
            let failure = match code {
                v5::ErrorCode::RateLimited => InviteFailure::RateLimited,
                v5::ErrorCode::NotSupported => InviteFailure::NotEnabled,
                v5::ErrorCode::InvalidRequest => InviteFailure::InvalidCode,
                _ => InviteFailure::Other(error.message),
            };
            Err(InviteRejected(failure).into())
        }
        other => Err(anyhow!("expected InviteResult, got 0x{other:04X}")),
    }
}

/// Open a TLS connection to the node and run the pre-auth invite bind against it.
pub async fn request(
    address: &str,
    trust: &TrustStore,
    identity: &Identity,
    code: &str,
) -> Result<InviteOutcome> {
    let connection = tokio::time::timeout(
        CONNECT_TIMEOUT,
        crate::net::transport::connect_with_peer(address, trust),
    )
    .await
    .context("gateway connection timed out")??;
    let mut stream = connection.stream;
    let mut seq = 0u32;
    tokio::time::timeout(CONNECT_TIMEOUT, bind(&mut stream, identity, code, &mut seq)).await?
}

/// The invite UI is offered only when the node advertises embedded Central. When the mode is
/// not known yet (no session yet), the explicit invite button stays available; an external-mode
/// node clears it as soon as its `Session` arrives without the `embedded_central` flag.
pub fn invite_ui_offered(capability_known: bool, embedded_central: bool) -> bool {
    !capability_known || embedded_central
}

#[cfg(test)]
#[path = "../../tests/unit/net/invite/tests.rs"]
mod tests;
