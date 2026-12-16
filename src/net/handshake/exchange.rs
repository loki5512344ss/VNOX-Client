use crate::net::trust::TransportError;
use crate::proto::error as v5_error;
use crate::proto::framing;
use crate::proto::v5::{
    self, Capability, ClientAuth, ClientFrame, client_frame, server_frame,
    transcript::{ClientAuthFields, ServerHelloFields, client_transcript, server_transcript},
};
use crate::util::encoding::hex;
use anyhow::{Result, anyhow, bail};
use tracing::{debug, info};

use super::{Outcome, validate_supplied_proof};

use crate::crypto::identity::Identity;

/// LNEx protocol version selected by this client.
pub const PROTOCOL_VERSION: u32 = 5;

/// Perform the v5 handshake inside an established TLS 1.3 connection.
///
/// * `binding` is the TLS exporter value, covered by both signatures.
/// * `trust_key` and `expected_identity` implement the identity pin: a server presenting a
///   different Ed25519 identity than the stored one is rejected before AUTH is sent.
pub async fn run(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    identity: &Identity,
    seq: &mut u32,
    binding: &[u8],
    trust_key: &str,
    expected_identity: Option<&str>,
) -> Result<Outcome> {
    run_inner(
        stream,
        identity,
        seq,
        binding,
        trust_key,
        expected_identity,
        None,
    )
    .await
}

/// Use one explicitly provided Central proof; the gateway verifies its issuer signature.
pub async fn run_with_proof(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    identity: &Identity,
    seq: &mut u32,
    binding: &[u8],
    trust_key: &str,
    expected_identity: Option<&str>,
    proof: Vec<u8>,
) -> Result<Outcome> {
    validate_supplied_proof(identity, &proof)?;
    run_inner(
        stream,
        identity,
        seq,
        binding,
        trust_key,
        expected_identity,
        Some(proof),
    )
    .await
}

fn handshake_error(error: &v5::Error) -> anyhow::Error {
    match v5_error::code(error) {
        v5::ErrorCode::UnsupportedVersion => TransportError::ProtocolMismatch(
            v5_error::unsupported_version_message(error.protocol_min, error.protocol_max),
        )
        .into(),
        code => anyhow!(
            "gateway rejected the handshake ({code:?}): {}",
            v5_error::display_message(error)
        ),
    }
}

fn normalize_capabilities(raw: &[i32]) -> Vec<Capability> {
    let mut capabilities = v5::codes::known_capabilities(raw);
    capabilities.sort_by_key(|capability| *capability as i32);
    capabilities.dedup();
    capabilities
}

pub(super) async fn run_inner(
    stream: &mut (impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin),
    identity: &Identity,
    seq: &mut u32,
    binding: &[u8],
    trust_key: &str,
    expected_identity: Option<&str>,
    supplied_proof: Option<Vec<u8>>,
) -> Result<Outcome> {
    let frame = framing::read_server_frame(stream).await?;
    if frame.request_id != 0 {
        bail!("invalid ServerHello request_id");
    }
    let hello = match frame.body {
        Some(server_frame::Body::ServerHello(hello)) => hello,
        Some(server_frame::Body::Error(error)) => return Err(handshake_error(&error)),
        _ => bail!("expected ServerHello"),
    };
    debug!("SERVER_HELLO node={}", hello.node_name);
    if hello.protocol_min > hello.protocol_max
        || !(hello.protocol_min..=hello.protocol_max).contains(&PROTOCOL_VERSION)
    {
        let message = v5_error::unsupported_version_message(hello.protocol_min, hello.protocol_max);
        return Err(TransportError::ProtocolMismatch(message).into());
    }
    if hello.server_pubkey.len() != 32 || hello.challenge.len() != 32 || hello.signature.len() != 64
    {
        bail!("invalid server handshake key/challenge/signature length");
    }

    let server_public: [u8; 32] = hello
        .server_pubkey
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("invalid server identity key"))?;
    let server_key = ed25519_dalek::VerifyingKey::from_bytes(&server_public)?;
    let signature = ed25519_dalek::Signature::from_slice(&hello.signature)?;
    let offered = normalize_capabilities(&hello.capabilities);
    let transcript = server_transcript(
        binding,
        &ServerHelloFields {
            protocol_min: hello.protocol_min,
            protocol_max: hello.protocol_max,
            capabilities: &offered,
            node_name: &hello.node_name,
            private_mode: hello.private_mode,
            server_pubkey: &hello.server_pubkey,
            challenge: &hello.challenge,
        },
    );
    server_key
        .verify_strict(&transcript, &signature)
        .map_err(|_| anyhow!("server handshake signature verification failed"))?;
    let server_identity = hex::encode(&server_public);
    if let Some(expected) = expected_identity
        && expected != server_identity
    {
        return Err(TransportError::IdentityChanged {
            address: trust_key.to_string(),
            expected: expected.to_string(),
            actual: server_identity,
        }
        .into());
    }

    let nickname = identity.nickname.trim();
    if nickname.is_empty() || nickname.chars().count() > 64 {
        bail!("nickname must be 1 to 64 characters after trimming");
    }
    let sk = identity
        .signing_key()
        .ok_or_else(|| anyhow!("no signing key"))?;
    use ed25519_dalek::Signer;

    let account_proof = match supplied_proof {
        Some(proof) => {
            validate_supplied_proof(identity, &proof)?;
            proof
        }
        None => crate::net::account::admission_proof(identity).await?,
    };
    anyhow::ensure!(
        !account_proof.is_empty(),
        "Central account sign-in required"
    );
    let wanted = v5::codes::CLIENT_CAPABILITIES;
    let mut auth = ClientAuth {
        protocol_version: PROTOCOL_VERSION,
        capabilities: v5::codes::capability_numbers(wanted),
        client_pubkey: sk.verifying_key().to_bytes().to_vec(),
        nickname: nickname.to_owned(),
        account_proof,
        signature: Vec::new(),
    };
    let auth_transcript = client_transcript(
        binding,
        &hello.server_pubkey,
        &hello.challenge,
        &hello.signature,
        &ClientAuthFields {
            protocol_version: auth.protocol_version,
            capabilities: wanted,
            client_pubkey: &auth.client_pubkey,
            nickname: &auth.nickname,
            account_proof: &auth.account_proof,
        },
    );
    auth.signature = sk.sign(&auth_transcript).to_bytes().to_vec();
    let request_id = framing::next_request_id(seq)?;
    framing::send_client_frame(
        stream,
        &ClientFrame {
            request_id,
            body: Some(client_frame::Body::ClientAuth(auth)),
        },
    )
    .await?;
    debug!("CLIENT_AUTH sent nick={nickname}");

    let frame = framing::read_server_frame(stream).await?;
    if frame.request_id != request_id {
        bail!(
            "gateway response request_id mismatch: expected {request_id}, got {}",
            frame.request_id
        );
    }
    let session = match frame.body {
        Some(server_frame::Body::Session(session)) => session,
        Some(server_frame::Body::Error(error)) => return Err(handshake_error(&error)),
        _ => bail!("expected Session"),
    };
    if session.session_id.is_empty() || session.token.is_empty() {
        bail!("invalid session response");
    }
    let capabilities = normalize_capabilities(&session.capabilities);
    info!(
        "authenticated, session {}",
        session.session_id.chars().take(8).collect::<String>()
    );
    Ok(Outcome {
        session_id: session.session_id,
        node_name: hello.node_name,
        private_mode: hello.private_mode,
        node_admin: session.node_admin,
        capabilities,
        embedded_central: false,
        server_identity,
    })
}
