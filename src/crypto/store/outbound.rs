//! Atomic outgoing message fanout and durable outbox confirmation.

use super::sessions::pin;
use super::state::clock::eligible;
use super::state::records::{Payload, Sent, Snapshot, copy, same_logical, uuid};
use super::{ALGORITHM, MAX_RECORDS, OlmMessage, OlmStore};
use anyhow::{Result, anyhow, bail, ensure};
use vodozemac::olm::Session;
use zeroize::Zeroizing;

impl OlmStore {
    /// Encrypt once, persist the exact request and sent history, then return it.
    /// Reusing a logical ID/target with different content is an error.
    pub fn prepare(
        &mut self,
        sender_account: &str,
        peer: &crate::proto::devices::PublicDevice,
        message_id: &str,
        content: &str,
        timestamp: i64,
    ) -> Result<crate::proto::devices::ToDeviceRequest> {
        self.prepare_fanout(
            sender_account,
            std::slice::from_ref(peer),
            message_id,
            content,
            timestamp,
        )?
        .pop()
        .ok_or_else(|| anyhow!("single-peer fanout produced no request"))
    }

    /// Encrypt one logical message for 1..16 distinct devices on one account.
    /// All ratchets, requests and the single history entry commit in ONE snapshot.
    /// No ciphertext is exposed if any target or the durable commit fails.
    pub fn prepare_fanout(
        &mut self,
        sender_account: &str,
        peers: &[crate::proto::devices::PublicDevice],
        message_id: &str,
        content: &str,
        timestamp: i64,
    ) -> Result<Vec<crate::proto::devices::ToDeviceRequest>> {
        ensure!(
            self.bound()? == sender_account,
            "sender account does not match store"
        );
        uuid(message_id)?;
        ensure!(content.len() <= 16_384, "Olm plaintext too large");
        ensure!(
            (1..=16).contains(&peers.len()),
            "fanout requires 1..16 devices"
        );
        for (index, peer) in peers.iter().enumerate() {
            self.check_peer(peer)?;
            ensure!(
                peer.account_id == peers[0].account_id,
                "fanout devices must belong to one recipient account"
            );
            ensure!(
                !peers[..index].iter().any(|p| p.device_id == peer.device_id),
                "duplicate fanout device"
            );
            ensure!(
                self.has_session(&peer.account_id, &peer.device_id),
                "Olm session required before prepare"
            );
        }
        let created_at = self.observe_time()?;
        // Persist terminal age observations even when a cached target is already
        // expired, but never commit any candidate ratchet/outbox in that case.
        if self.state.sends.iter().any(|send| {
            send.message.message_id == message_id
                && peers.iter().any(|peer| {
                    send.message.recipient_account_id == peer.account_id
                        && send.message.recipient_device_id == peer.device_id
                })
                && !eligible(send.created_at, created_at)
        }) {
            self.checkpoint_time(created_at)?;
            bail!("uncertain send expired; automatic retry forbidden");
        }
        let mut candidate = self.candidate()?;
        let mut requests = Vec::with_capacity(peers.len());
        let mut changed = false;
        for peer in peers {
            let (request, mutated) = prepare_candidate(
                &mut candidate,
                sender_account,
                peer,
                message_id,
                content,
                timestamp,
                created_at,
            )?;
            requests.push(request);
            changed |= mutated;
        }
        if changed || candidate.retry_high_water > self.clock.durable_high_water.get() {
            self.commit(candidate)?;
        }
        Ok(requests)
    }

    /// Exact unconfirmed sends still eligible for seven-day bounded retry.
    /// Expired sends remain durable and are never automatically re-encrypted.
    pub fn pending(&self) -> Vec<crate::proto::devices::ToDeviceRequest> {
        let Ok(now) = self.retry_checkpoint() else {
            return Vec::new();
        };
        self.state
            .sends
            .iter()
            .filter(|s| !s.confirmed && eligible(s.created_at, now))
            .map(|s| s.request.clone())
            .collect()
    }

    /// Mark sent only after the gateway's durable successful commit reply.
    pub fn confirm_sent(&mut self, request_id: &str) -> Result<()> {
        self.bound()?;
        uuid(request_id)?;
        let mut candidate = self.candidate()?;
        let send = candidate
            .sends
            .iter_mut()
            .find(|s| s.request.request_id == request_id)
            .ok_or_else(|| anyhow!("unknown send request"))?;
        if send.confirmed {
            return Ok(());
        }
        send.confirmed = true;
        self.commit(candidate)
    }
}

// This helper changes only a disposable candidate; it never writes or exposes
// requests outside the enclosing all-target transaction.
fn prepare_candidate(
    candidate: &mut Snapshot,
    sender_account: &str,
    peer: &crate::proto::devices::PublicDevice,
    message_id: &str,
    content: &str,
    timestamp: i64,
    created_at: i64,
) -> Result<(crate::proto::devices::ToDeviceRequest, bool)> {
    let message = OlmMessage {
        message_id: message_id.to_owned(),
        sender_account_id: sender_account.to_owned(),
        sender_device_id: candidate.device_id.clone(),
        recipient_account_id: peer.account_id.clone(),
        recipient_device_id: peer.device_id.clone(),
        content: content.to_owned(),
        timestamp,
    };
    let has_history = if let Some(existing) = candidate.history.iter().find(|m| {
        m.message_id == message_id
            && m.sender_account_id == sender_account
            && m.sender_device_id == candidate.device_id
    }) {
        ensure!(
            same_logical(existing, &message),
            "logical message id reused with altered body"
        );
        true
    } else {
        false
    };
    if let Some(existing) = candidate.sends.iter().find(|s| {
        s.message.message_id == message_id
            && s.message.recipient_account_id == peer.account_id
            && s.message.recipient_device_id == peer.device_id
    }) {
        ensure!(
            existing.message == message,
            "logical message id reused with altered body"
        );
        ensure!(
            eligible(existing.created_at, created_at),
            "uncertain send expired; automatic retry forbidden"
        );
        return Ok((existing.request.clone(), false));
    }
    ensure!(
        candidate.sends.len() < MAX_RECORDS,
        "send history capacity reached"
    );
    ensure!(
        has_history || candidate.history.len() < MAX_RECORDS,
        "message history capacity reached"
    );
    let index = pin(candidate, peer)?;
    let pickle = candidate.peers[index]
        .sessions
        .last()
        .ok_or_else(|| anyhow!("Olm session required before prepare"))?;
    let mut session = Session::from_pickle(copy(pickle)?);
    let plaintext = Zeroizing::new(serde_json::to_vec(&Payload {
        version: 1,
        message: message.clone(),
    })?);
    let (message_type, ciphertext) = session.encrypt(&*plaintext)?.to_parts();
    ensure!(
        !ciphertext.is_empty() && ciphertext.len() <= 16_384,
        "Olm ciphertext exceeds 16 KiB"
    );
    let request = crate::proto::devices::ToDeviceRequest {
        request_id: crate::proto::devices::new_request_id(),
        body: Some(crate::proto::devices::to_device_request::Body::Send(
            crate::proto::devices::ToDeviceSend {
                recipient_account_id: peer.account_id.clone(),
                recipient_device_id: peer.device_id.clone(),
                algorithm: ALGORITHM.to_owned(),
                message_type: u32::try_from(message_type)?,
                ciphertext,
            },
        )),
    };
    let last = candidate.peers[index]
        .sessions
        .last_mut()
        .ok_or_else(|| anyhow!("missing Olm session"))?;
    *last = session.pickle();
    if !has_history {
        candidate.history.push(message.clone());
    }
    candidate.sends.push(Sent {
        message,
        request: request.clone(),
        created_at,
        confirmed: false,
    });
    Ok((request, true))
}
