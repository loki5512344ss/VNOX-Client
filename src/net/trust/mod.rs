//! Server trust for the TLS 1.3 control connection (LNEx v4).
//!
//! Model (see `VNOX-Server/docs/02-protocol/tls.md`):
//! * a stored **pin** (SHA-256 of the certificate SubjectPublicKeyInfo) always wins,
//! * without a record a certificate valid for the host name under the bundled public roots is
//!   accepted (`ca` trust),
//! * otherwise the user must confirm the fingerprint once (trust on first use),
//! * a changed fingerprint is a hard error, never an automatic downgrade.
mod error;
mod fingerprint;
mod store;

pub use error::{TransportError, TrustProblem};
pub use fingerprint::{display_fingerprint, normalize_fingerprint, spki_der, spki_fingerprint};
pub use store::{ServerRecord, TrustKind, TrustStore};

use anyhow::{Context, Result, bail};

/// Default gateway port.
pub const DEFAULT_PORT: u16 = 7600;

/// A parsed server address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAddress {
    pub host: String,
    pub port: u16,
    /// Normalised `host:port` key used by the trust store.
    pub key: String,
}

/// Parse `host`, `host:port`, `[v6]:port`, optionally prefixed with `lnexs://` or `lnex://`.
/// Both schemes mean TLS 1.3; plaintext does not exist anymore.
pub fn parse_address(address: &str) -> Result<ServerAddress> {
    let authority = address
        .strip_prefix("lnexs://")
        .or_else(|| address.strip_prefix("lnex://"))
        .unwrap_or(address)
        .trim();
    if authority.contains('/')
        || authority.contains('@')
        || authority.contains('?')
        || authority.contains('#')
        || authority.contains(char::is_whitespace)
    {
        bail!("expected a server host and port");
    }
    let (host, port) = if let Some(value) = authority.strip_prefix('[') {
        let (host, tail) = value.split_once(']').context("invalid IPv6 address")?;
        let port = if tail.is_empty() {
            DEFAULT_PORT
        } else {
            tail.strip_prefix(':')
                .context("invalid server address")?
                .parse()?
        };
        (host, port)
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        (host, port.parse()?)
    } else {
        (authority, DEFAULT_PORT)
    };
    if host.is_empty() {
        bail!("server host is empty");
    }
    let host = host.to_ascii_lowercase();
    let key = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    Ok(ServerAddress { host, port, key })
}

#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/net__trust__tests.rs"
    ));
}
