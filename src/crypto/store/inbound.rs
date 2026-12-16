//! Authenticated incoming messages, ratchet commits and delivery deduplication.

use super::sessions::pin;
use super::state::records::{Delivery, Payload, copy, curve, same_logical, uuid};
use super::{ALGORITHM, MAX_RECORDS, MAX_SESSIONS, OlmMessage, OlmStore};
use anyhow::{Context, Result, anyhow, bail, ensure};
use sha2::{Digest, Sha256};
use vodozemac::olm::{Account, OlmMessage as CipherMessage, Session, SessionConfig};
use zeroize::Zeroizing;

impl OlmStore {
    /// Authenticate/decrypt and commit ratchet, delivery/logical dedup and history
    /// together. Only a successful return (including `None`) is safe to ACK.
    pub fn receive(
        &mut self,
        own_account: &str,
        envelope: &crate::proto::devices::ToDeviceEnvelope,
        peer: &crate::proto::devices::PublicDevice,
    ) -> Result<Option<OlmMessage>> {
        ensure!(
            self.bound()? == own_account,
            "recipient account does not match store"
        );
        self.check_peer(peer)?;
        uuid(&envelope.delivery_id)?;
        ensure!(
            envelope.algorithm == ALGORITHM && envelope.message_type <= 1,
            "invalid Olm algorithm/type"
        );
        ensure!(
            envelope.sender_account_id == peer.account_id
                && envelope.sender_device_id == peer.device_id,
            "envelope sender mismatch"
        );
        let bundle = peer
            .bundle
            .as_ref()
            .ok_or_else(|| anyhow!("missing peer bundle"))?;
        ensure!(
            envelope.sender_key == bundle.identity_curve25519,
            "envelope sender key mismatch"
        );
        ensure!(
            !envelope.ciphertext.is_empty() && envelope.ciphertext.len() <= 16_384,
            "invalid Olm ciphertext size"
        );
        let digest = Sha256::digest(serde_json::to_vec(envelope)?).to_vec();
        if let Some(prior) = self
            .state
            .deliveries
            .iter()
            .find(|d| d.id == envelope.delivery_id)
        {
            ensure!(
                prior.digest == digest,
                "delivery id reused with altered envelope"
            );
            return Ok(None);
        }
        let encrypted = CipherMessage::from_parts(
            usize::try_from(envelope.message_type)?,
            &envelope.ciphertext,
        )?;
        let mut candidate = self.candidate()?;
        ensure!(
            candidate.deliveries.len() < MAX_RECORDS,
            "inbox delivery capacity reached"
        );
        let index = pin(&mut candidate, peer)?;
        let mut decrypted = None;
        for slot in (0..candidate.peers[index].sessions.len()).rev() {
            let mut session = Session::from_pickle(copy(&candidate.peers[index].sessions[slot])?);
            if let Ok(plaintext) = session.decrypt(&encrypted) {
                candidate.peers[index].sessions.remove(slot);
                candidate.peers[index].sessions.push(session.pickle());
                decrypted = Some(plaintext);
                break;
            }
        }
        let plaintext = match decrypted {
            Some(plaintext) => plaintext,
            None => {
                let CipherMessage::PreKey(prekey) = &encrypted else {
                    bail!("no Olm session could authenticate message")
                };
                ensure!(
                    candidate.peers[index].sessions.len() < MAX_SESSIONS,
                    "Olm session capacity reached; refusing eviction"
                );
                let mut account = Account::from_pickle(copy(&candidate.account)?);
                let inbound = account.create_inbound_session(
                    SessionConfig::version_1(),
                    curve(&bundle.identity_curve25519)?,
                    prekey,
                )?;
                candidate.account = account.pickle();
                candidate.peers[index]
                    .sessions
                    .push(inbound.session.pickle());
                inbound.plaintext
            }
        };
        let plaintext = Zeroizing::new(plaintext);
        let payload: Payload =
            serde_json::from_slice(&plaintext).context("invalid authenticated Olm payload")?;
        ensure!(payload.version == 1, "unsupported Olm payload version");
        let message = payload.message;
        uuid(&message.message_id)?;
        ensure!(
            message.sender_account_id == peer.account_id
                && message.sender_device_id == peer.device_id
                && message.recipient_account_id == own_account
                && message.recipient_device_id == candidate.device_id,
            "authenticated Olm payload identity mismatch"
        );
        let prior = candidate.history.iter().find(|m| {
            m.sender_account_id == peer.account_id
                && m.sender_device_id == peer.device_id
                && m.message_id == message.message_id
        });
        let duplicate = if let Some(prior) = prior {
            ensure!(
                same_logical(prior, &message),
                "logical message id reused with altered body"
            );
            true
        } else {
            false
        };
        if !duplicate {
            ensure!(
                candidate.history.len() < MAX_RECORDS,
                "message history capacity reached"
            );
            candidate.history.push(message.clone());
        }
        candidate.deliveries.push(Delivery {
            id: envelope.delivery_id.clone(),
            digest,
        });
        self.commit(candidate)?;
        Ok((!duplicate).then_some(message))
    }
}
