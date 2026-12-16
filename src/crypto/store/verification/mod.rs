//! Explicit peer trust and logical-message gateway acceptance queries.
use super::sessions::validate_peer;
use super::{OlmMessage, OlmStore};
use anyhow::{Result, ensure};

impl OlmStore {
    /// Unconfirmed logical sends for terminal reporting, including expired records.
    /// This read does not authorize retries or depend on a healthy persistence clock.
    pub fn unconfirmed_messages(&self) -> Vec<OlmMessage> {
        self.state
            .sends
            .iter()
            .filter(|send| !send.confirmed)
            .map(|send| send.message.clone())
            .collect()
    }

    /// Return the remembered identity when this directory device differs.
    pub fn identity_change(
        &self,
        replacement: &crate::proto::devices::PublicDevice,
    ) -> Option<crate::proto::devices::PublicDevice> {
        self.state
            .peers
            .iter()
            .find(|peer| {
                peer.device.device_id == replacement.device_id && peer.device != *replacement
            })
            .map(|peer| peer.device.clone())
    }

    /// Atomically accept an exact replacement after an explicit user decision.
    /// Unconfirmed ciphertext cannot safely be re-encrypted for replacement keys.
    pub fn trust_device(
        &mut self,
        expected: &crate::proto::devices::PublicDevice,
        replacement: &crate::proto::devices::PublicDevice,
    ) -> Result<()> {
        self.bound()?;
        validate_peer(expected)?;
        validate_peer(replacement)?;
        ensure!(
            expected.account_id == replacement.account_id
                && expected.device_id == replacement.device_id
                && replacement.device_id != self.state.device_id,
            "trust replacement must belong to the same remote account and device"
        );
        ensure!(
            self.identity_change(replacement).as_ref() == Some(expected),
            "trust decision no longer matches the remembered identity"
        );
        ensure!(
            !self
                .state
                .sends
                .iter()
                .any(|send| !send.confirmed
                    && send.message.recipient_device_id == expected.device_id),
            "unconfirmed ciphertext retained; resolve the old operation before changing trust"
        );
        let mut candidate = self.candidate()?;
        let peer = candidate
            .peers
            .iter_mut()
            .find(|peer| peer.device == *expected)
            .ok_or_else(|| anyhow::anyhow!("remembered peer disappeared"))?;
        peer.device = replacement.clone();
        peer.sessions.clear();
        // An explicit replacement retires old bootstrap claims. They are never
        // replayed against the new keys; no ciphertext/ratchet is regenerated.
        candidate
            .claims
            .retain(|claim| claim.peer.device_id != expected.device_id);
        self.commit(candidate)
    }

    /// Identify the logical message belonging to a retained durable request.
    pub fn message_for_request(&self, request_id: &str) -> Option<OlmMessage> {
        self.state
            .sends
            .iter()
            .find(|send| send.request.request_id == request_id)
            .map(|send| send.message.clone())
    }

    /// True only when every ciphertext of this exact logical message was accepted.
    pub fn message_confirmed(&self, message: &OlmMessage) -> bool {
        let mut found = false;
        for send in self.state.sends.iter().filter(|send| {
            send.message.message_id == message.message_id
                && send.message.recipient_account_id == message.recipient_account_id
                && send.message.sender_device_id == message.sender_device_id
        }) {
            found = true;
            if !send.confirmed {
                return false;
            }
        }
        found
    }
}
