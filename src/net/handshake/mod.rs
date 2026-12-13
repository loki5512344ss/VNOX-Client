mod exchange;
mod proof;
pub use exchange::{run, run_with_proof};
pub(crate) use proof::validate_supplied_proof;

use crate::proto::wire;

const SERVER_HELLO_CONTEXT: &[u8] = b"VNOX-LNEx-v4-server-hello\0";
const CLIENT_AUTH_CONTEXT: &[u8] = b"VNOX-LNEx-v4-client-auth\0";

/// Bytes signed by the server identity: context, TLS exporter, HELLO without signature.
pub fn server_hello_transcript(binding: &[u8], unsigned_hello: &[u8]) -> Vec<u8> {
    let mut out = SERVER_HELLO_CONTEXT.to_vec();
    out.extend_from_slice(binding);
    out.extend_from_slice(unsigned_hello);
    out
}

/// Bytes signed by the client identity. The TLS exporter makes the signature valid for
/// this connection only, so it cannot be relayed to another server or connection.
pub fn client_auth_transcript(
    binding: &[u8],
    signed_hello: &[u8],
    unsigned_auth: &[u8],
) -> Vec<u8> {
    let mut out = CLIENT_AUTH_CONTEXT.to_vec();
    out.extend_from_slice(binding);
    out.extend_from_slice(&(signed_hello.len() as u32).to_be_bytes());
    out.extend_from_slice(signed_hello);
    out.extend_from_slice(unsigned_auth);
    out
}

/// What the handshake learned about the server and the new session.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub session_id: String,
    pub node_name: String,
    pub private_mode: bool,
    pub node_admin: bool,
    pub live_profiles: bool,
    pub node_settings: bool,
    pub channel_structure: bool,
    pub forums: bool,
    pub lnex_phase1: bool,
    pub embedded_central: bool,
    /// Lower-case hex Ed25519 identity of the server.
    pub server_identity: String,
}

impl Outcome {
    /// Report supported optional features only when advertised by this gateway.
    pub fn client_features(&self) -> Option<wire::ClientFeatures> {
        (self.node_settings
            || self.channel_structure
            || self.forums
            || self.lnex_phase1
            || self.embedded_central)
            .then_some(wire::ClientFeatures {
                node_settings: self.node_settings,
                channel_structure: self.channel_structure,
                forums: self.forums,
                lnex_phase1: self.lnex_phase1,
                embedded_central: self.embedded_central,
            })
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/net/handshake/tests/mod.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/unit/net/handshake/capability_tests.rs"]
mod capability_tests;
