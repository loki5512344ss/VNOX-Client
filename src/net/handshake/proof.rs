use crate::crypto::identity::Identity;
use crate::util::encoding::hex;
use anyhow::{Result, anyhow};

/// Local input checks never establish issuer trust; only the gateway can admit the proof.
pub(crate) fn validate_supplied_proof(identity: &Identity, proof: &[u8]) -> Result<()> {
    #[derive(serde::Deserialize, serde::Serialize)]
    #[serde(deny_unknown_fields)]
    struct Envelope {
        claims: String,
        signature: String,
    }

    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    // Unread fields enforce the gateway's shape; validate_proof checks their values below.
    #[allow(
        dead_code,
        reason = "Serde validates the optional admission metadata shape before gateway verification."
    )]
    struct Claims {
        // Metadata is shape-checked here; the gateway decides which values to publish.
        #[serde(default)]
        display_name: Option<String>,
        #[serde(default)]
        avatar_url: Option<String>,
        version: u32,
        issuer: String,
        subject: String,
        public_key: String,
        issued_at: i64,
        expires_at: i64,
        audience: String,
    }

    let validate = || -> Result<()> {
        anyhow::ensure!(
            !proof.is_empty() && proof.len() <= 8192,
            "invalid account proof size"
        );
        let key = identity
            .signing_key()
            .ok_or_else(|| anyhow!("missing signing key"))?;
        anyhow::ensure!(
            hex::encode(&key.verifying_key().to_bytes()) == identity.pubkey_hex,
            "identity key mismatch"
        );
        let envelope: Envelope = serde_json::from_slice(proof)?;
        let claims_bytes = hex::decode(&envelope.claims)?;
        anyhow::ensure!(claims_bytes.len() <= 4096, "account claims too large");
        let claims: Claims = serde_json::from_slice(&claims_bytes)?;
        crate::net::account::validate_proof(
            &serde_json::json!({"account_proof": envelope}),
            identity,
        )?;
        anyhow::ensure!(claims.issued_at > 0, "invalid proof issue time");
        anyhow::ensure!(
            uuid::Uuid::parse_str(&claims.subject)
                .ok()
                .is_some_and(|id| !id.is_nil()),
            "invalid account subject"
        );
        Ok(())
    };
    validate().map_err(|_| crate::net::account::SignInRequired.into())
}
