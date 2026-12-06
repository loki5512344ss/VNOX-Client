use super::verifier::{Mode, Observed, TrustVerifier};
use super::{ALPN, BINDING_LEN, Connected, EXPORTER_LABEL, Stream};
use crate::net::trust::{TransportError, TrustKind, TrustStore, parse_address};
use anyhow::{Context, Result};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::ServerName;
use std::sync::{Arc, Mutex};
use tokio::net::TcpStream;

/// Connect, verify and return the TLS stream plus the channel binding.
pub async fn connect(address: &str, trust: &TrustStore) -> Result<Stream> {
    Ok(connect_with_peer(address, trust).await?.stream)
}

pub async fn connect_with_peer(address: &str, trust: &TrustStore) -> Result<Connected> {
    let parsed = parse_address(address)?;
    let tcp = TcpStream::connect((parsed.host.as_str(), parsed.port))
        .await
        .context("connect to gateway")?;
    tcp.set_nodelay(true)?;
    let peer = tcp.peer_addr()?;
    let record = trust.get(&parsed.key);
    let (mode, pin) = match &record {
        Some(r) if r.trust == TrustKind::Pin => (Mode::Pin, r.spki_sha256.clone()),
        Some(_) => (Mode::Ca, None),
        None => (Mode::Probe, None),
    };
    #[allow(
        deprecated,
        reason = "preserve existing ring backend; review provider migration separately"
    )]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let webpki = WebPkiServerVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build()
        .context("build public certificate verifier")?;
    let observed = Arc::new(Mutex::new(Observed::default()));
    let verifier = Arc::new(TrustVerifier {
        mode,
        pin,
        webpki,
        algorithms: provider.signature_verification_algorithms,
        observed: observed.clone(),
    });
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    config.alpn_protocols = vec![ALPN.to_vec()];
    let server_name =
        ServerName::try_from(parsed.host.clone()).context("invalid TLS server name")?;
    let tls = match tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(server_name, tcp)
        .await
    {
        Ok(tls) => tls,
        Err(error) => {
            return Err(map_tls_error(
                error,
                &parsed.key,
                mode,
                record.as_ref().and_then(|r| r.spki_sha256.as_deref()),
                &observed,
            ));
        }
    };
    let seen = observed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if mode == Mode::Probe {
        if seen.ca_valid {
            // A publicly valid certificate for this host name: remember it, no prompt.
            drop(seen);
            if let Err(error) = trust.trust_public_ca(&parsed.key) {
                tracing::warn!(%error, "could not save trust record");
            }
        } else {
            let fingerprint = seen.fingerprint.clone().unwrap_or_default();
            return Err(TransportError::UntrustedServer {
                address: parsed.key,
                fingerprint,
            }
            .into());
        }
    } else {
        drop(seen);
    }
    let connection = tls.get_ref().1;
    if connection.protocol_version() != Some(rustls::ProtocolVersion::TLSv1_3)
        || connection.alpn_protocol() != Some(ALPN)
    {
        return Err(TransportError::ProtocolMismatch(
            "The server did not negotiate TLS 1.3 with LNEx v4. Ask its owner to update the server."
                .into(),
        )
        .into());
    }
    let binding = connection
        .export_keying_material([0u8; BINDING_LEN], EXPORTER_LABEL, None)
        .context("TLS exporter unavailable")?;
    Ok(Connected {
        stream: Box::new(tls),
        peer,
        binding,
        record: trust.get(&parsed.key),
        trust_key: parsed.key,
    })
}

const NOT_TLS13: &str = "The server does not speak TLS 1.3 (LNEx v4). It is probably an outdated server or a non-VNOX port, ask its owner to update it.";

fn map_tls_error(
    error: std::io::Error,
    key: &str,
    mode: Mode,
    pin: Option<&str>,
    observed: &Mutex<Observed>,
) -> anyhow::Error {
    let seen = observed
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if mode == Mode::Pin && seen.mismatch {
        return TransportError::FingerprintChanged {
            address: key.to_string(),
            expected: pin.unwrap_or_default().to_string(),
            actual: seen.fingerprint.clone().unwrap_or_default(),
        }
        .into();
    }
    if mode == Mode::Ca
        && let Some(reason) = &seen.ca_error
    {
        return TransportError::CertificateInvalid {
            address: key.to_string(),
            reason: reason.clone(),
        }
        .into();
    }
    let rustls_error = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<rustls::Error>());
    match rustls_error {
        Some(
            rustls::Error::InvalidMessage(_)
            | rustls::Error::PeerIncompatible(_)
            | rustls::Error::PeerMisbehaved(_),
        ) => TransportError::ProtocolMismatch(NOT_TLS13.into()).into(),
        Some(rustls::Error::AlertReceived(
            rustls::AlertDescription::ProtocolVersion
            | rustls::AlertDescription::NoApplicationProtocol
            | rustls::AlertDescription::HandshakeFailure
            | rustls::AlertDescription::InsufficientSecurity,
        )) => TransportError::ProtocolMismatch(NOT_TLS13.into()).into(),
        _ if error.kind() == std::io::ErrorKind::UnexpectedEof => {
            TransportError::ProtocolMismatch(NOT_TLS13.into()).into()
        }
        _ => anyhow::Error::new(error).context("TLS handshake failed"),
    }
}
