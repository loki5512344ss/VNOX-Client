//! TLS 1.3 transport. There is no plaintext mode and no fallback after any error.
mod connect;
mod verifier;
pub use connect::{connect, connect_with_peer};

use crate::net::trust::ServerRecord;
use tokio::io::{AsyncRead, AsyncWrite};

pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> AsyncStream for T {}
pub type Stream = Box<dyn AsyncStream>;

/// ALPN protocol id required from the gateway.
pub const ALPN: &[u8] = b"vnox-lnex/4";
/// TLS exporter label of the channel binding (must match the gateway).
pub const EXPORTER_LABEL: &[u8] = b"EXPORTER-VNOX-LNEx-v4-channel-binding";
/// Length of the exported channel binding.
pub const BINDING_LEN: usize = 32;

pub struct Connected {
    pub stream: Stream,
    pub peer: std::net::SocketAddr,
    /// TLS exporter value of this connection, signed by both sides of the LNEx handshake.
    pub binding: [u8; BINDING_LEN],
    /// Trust store key (`host:port`).
    pub trust_key: String,
    /// Stored record at connect time (for the identity check).
    pub record: Option<ServerRecord>,
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__transport__tests.rs"
    ));
}
