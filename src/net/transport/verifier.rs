use crate::net::trust::spki_fingerprint;
use rustls::client::WebPkiServerVerifier;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, DigitallySignedStruct, SignatureScheme};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    /// Certificate SPKI must equal the stored pin.
    Pin,
    /// Certificate must pass public WebPKI validation.
    Ca,
    /// Unknown server: finish the handshake to learn the fingerprint, send nothing.
    Probe,
}

#[derive(Default, Debug)]
pub(super) struct Observed {
    pub(super) fingerprint: Option<String>,
    pub(super) mismatch: bool,
    pub(super) ca_valid: bool,
    pub(super) ca_error: Option<String>,
}

#[derive(Debug)]
pub(super) struct TrustVerifier {
    pub(super) mode: Mode,
    pub(super) pin: Option<String>,
    pub(super) webpki: Arc<WebPkiServerVerifier>,
    pub(super) algorithms: rustls::crypto::WebPkiSupportedAlgorithms,
    pub(super) observed: Arc<Mutex<Observed>>,
}

impl TrustVerifier {
    fn observe<R>(&self, f: impl FnOnce(&mut Observed) -> R) -> R {
        f(&mut self
            .observed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner))
    }
}

impl ServerCertVerifier for TrustVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let fingerprint = spki_fingerprint(end_entity.as_ref())
            .map_err(|_| rustls::Error::InvalidCertificate(CertificateError::BadEncoding))?;
        self.observe(|o| o.fingerprint = Some(fingerprint.clone()));
        let public = || {
            self.webpki.verify_server_cert(
                end_entity,
                intermediates,
                server_name,
                ocsp_response,
                now,
            )
        };
        match self.mode {
            Mode::Pin => {
                if self.pin.as_deref() == Some(fingerprint.as_str()) {
                    Ok(ServerCertVerified::assertion())
                } else {
                    self.observe(|o| o.mismatch = true);
                    Err(rustls::Error::InvalidCertificate(
                        CertificateError::ApplicationVerificationFailure,
                    ))
                }
            }
            Mode::Ca => public().inspect_err(|e| {
                self.observe(|o| o.ca_error = Some(e.to_string()));
            }),
            Mode::Probe => {
                // Accept only to complete the handshake; the caller drops the connection
                // before any LNEx byte is sent unless the certificate is publicly valid.
                if public().is_ok() {
                    self.observe(|o| o.ca_valid = true);
                }
                Ok(ServerCertVerified::assertion())
            }
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}
