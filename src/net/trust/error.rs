/// Why a connection was stopped for trust reasons. Downcast from `anyhow::Error`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// No trust record and no valid public certificate: the user must confirm `fingerprint`.
    UntrustedServer {
        address: String,
        fingerprint: String,
    },
    /// The pinned fingerprint of a known server changed.
    FingerprintChanged {
        address: String,
        expected: String,
        actual: String,
    },
    /// The server authenticated with another Ed25519 identity than the stored one.
    IdentityChanged {
        address: String,
        expected: String,
        actual: String,
    },
    /// A server marked as CA trusted no longer presents a valid public certificate.
    CertificateInvalid { address: String, reason: String },
    /// The peer does not speak TLS 1.3 / LNEx v5.
    ProtocolMismatch(String),
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UntrustedServer {
                address,
                fingerprint,
            } => write!(
                f,
                "server {address} is not trusted yet (fingerprint {fingerprint})"
            ),
            Self::FingerprintChanged {
                address,
                expected,
                actual,
            } => write!(
                f,
                "certificate fingerprint of {address} changed: expected {expected}, received {actual}"
            ),
            Self::IdentityChanged {
                address,
                expected,
                actual,
            } => write!(
                f,
                "server identity of {address} changed: expected {expected}, received {actual}"
            ),
            Self::CertificateInvalid { address, reason } => {
                write!(f, "certificate of {address} is not valid: {reason}")
            }
            Self::ProtocolMismatch(message) => f.write_str(message),
        }
    }
}
impl std::error::Error for TransportError {}

/// A trust decision the UI has to present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrustProblem {
    Untrusted {
        address: String,
        fingerprint: String,
    },
    FingerprintChanged {
        address: String,
        expected: String,
        actual: String,
    },
    IdentityChanged {
        address: String,
        expected: String,
        actual: String,
    },
}

impl TransportError {
    /// The trust prompt for this error, if the user can act on it.
    pub fn trust_problem(&self) -> Option<TrustProblem> {
        match self.clone() {
            Self::UntrustedServer {
                address,
                fingerprint,
            } => Some(TrustProblem::Untrusted {
                address,
                fingerprint,
            }),
            Self::FingerprintChanged {
                address,
                expected,
                actual,
            } => Some(TrustProblem::FingerprintChanged {
                address,
                expected,
                actual,
            }),
            Self::IdentityChanged {
                address,
                expected,
                actual,
            } => Some(TrustProblem::IdentityChanged {
                address,
                expected,
                actual,
            }),
            _ => None,
        }
    }
}
