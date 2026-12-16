//! Account binding, prekey reservations, sessions and peer key pinning.

use super::state::clock::eligible;
use super::state::records::{Claim, Peer, Snapshot, copy, curve, uuid};
use super::{MAX_PEERS, MAX_PRIVATE_PREKEYS, OlmStore};
use anyhow::{Context, Result, anyhow, ensure};
use vodozemac::olm::{Account, SessionConfig};

impl OlmStore {
    /// Bind once to the registered Central account. Rebinding is forbidden.
    pub fn bind_account(&mut self, account_id: &str) -> Result<()> {
        self.ready()?;
        uuid(account_id)?;
        if let Some(bound) = &self.state.account_id {
            ensure!(bound == account_id, "Olm account binding is immutable");
            return Ok(());
        }
        let mut candidate = self.candidate()?;
        candidate.account_id = Some(account_id.to_owned());
        self.commit(candidate)
    }

    /// Generate fresh, monotonically numbered prekeys and reserve them durably.
    /// They are marked published before return: uncertain uploads must never reuse
    /// this batch. Refill errors rather than evicting undelivered private keys.
    pub fn generate_prekeys(
        &mut self,
        count: usize,
    ) -> Result<Vec<crate::proto::devices::PublicPrekey>> {
        self.bound()?;
        ensure!(
            (1..=100).contains(&count),
            "prekey batch must contain 1..100 keys"
        );
        let mut candidate = self.candidate()?;
        let mut account = Account::from_pickle(copy(&candidate.account)?);
        ensure!(
            account
                .stored_one_time_key_count()
                .checked_add(count)
                .is_some_and(|n| n <= MAX_PRIVATE_PREKEYS),
            "private prekey capacity reached; deliver pending messages before refill"
        );
        let generated = account.generate_one_time_keys(count);
        ensure!(
            generated.removed.is_empty() && generated.created.len() == count,
            "refusing private prekey eviction"
        );
        let mut keys = Vec::with_capacity(count);
        for key in generated.created {
            ensure!(
                candidate.next_prekey <= i64::MAX as u64,
                "prekey counter exhausted"
            );
            keys.push(crate::proto::devices::PublicPrekey {
                key_id: candidate.next_prekey.to_string(),
                key: key.as_bytes().to_vec(),
            });
            candidate.next_prekey = candidate
                .next_prekey
                .checked_add(1)
                .ok_or_else(|| anyhow!("prekey counter overflow"))?;
        }
        account.mark_keys_as_published();
        candidate.account = account.pickle();
        self.commit(candidate)?;
        Ok(keys)
    }

    /// Durably create/reuse a claim before sending it to the gateway.
    /// An expired uncertain claim is retained and requires explicit recovery.
    pub fn pending_claim(
        &mut self,
        peer: &crate::proto::devices::PublicDevice,
    ) -> Result<crate::proto::devices::DeviceRequest> {
        self.bound()?;
        self.check_peer(peer)?;
        ensure!(
            !self.has_session(&peer.account_id, &peer.device_id),
            "Olm session already exists"
        );
        if let Some(claim) = self.state.claims.iter().find(|c| same_peer(&c.peer, peer)) {
            let request = claim.request.clone();
            self.check_retry(&request.request_id)?;
            return Ok(request);
        }
        let current = self.observe_time()?;
        let mut candidate = self.candidate()?;
        pin(&mut candidate, peer)?;
        ensure!(candidate.claims.len() < MAX_PEERS, "claim capacity reached");
        let request = crate::proto::devices::DeviceRequest {
            request_id: crate::proto::devices::new_request_id(),
            body: Some(crate::proto::devices::device_request::Body::ClaimPrekey(
                crate::proto::devices::DeviceClaimPrekey {
                    account_id: peer.account_id.clone(),
                    device_id: peer.device_id.clone(),
                },
            )),
        };
        candidate.claims.push(Claim {
            peer: peer.clone(),
            request: request.clone(),
            created_at: current,
        });
        self.commit(candidate)?;
        Ok(request)
    }

    /// Pending exact claim requests within the server's seven-day retry window.
    pub fn claims(&self) -> Vec<crate::proto::devices::DeviceRequest> {
        let Ok(now) = self.retry_checkpoint() else {
            return Vec::new();
        };
        self.state
            .claims
            .iter()
            .filter(|c| eligible(c.created_at, now))
            .map(|c| c.request.clone())
            .collect()
    }

    /// Create an outbound session with a claimed key, atomically clearing its claim.
    /// Existing sessions/pinned identities cannot be silently replaced.
    pub fn ensure_session(
        &mut self,
        peer: &crate::proto::devices::PublicDevice,
        prekey: Option<&crate::proto::devices::PublicPrekey>,
    ) -> Result<()> {
        self.bound()?;
        self.check_peer(peer)?;
        if self.has_session(&peer.account_id, &peer.device_id) {
            if prekey.is_some()
                && self
                    .state
                    .claims
                    .iter()
                    .any(|claim| same_peer(&claim.peer, peer))
            {
                let mut candidate = self.candidate()?;
                candidate
                    .claims
                    .retain(|claim| !same_peer(&claim.peer, peer));
                self.commit(candidate)?;
            }
            return Ok(());
        }
        let prekey = prekey.ok_or_else(|| anyhow!("peer one-time key required"))?;
        let number: i64 = prekey.key_id.parse().context("invalid prekey id")?;
        ensure!(
            number > 0 && number.to_string() == prekey.key_id,
            "invalid prekey id"
        );
        let key = curve(&prekey.key)?;
        let mut candidate = self.candidate()?;
        let index = pin(&mut candidate, peer)?;
        let account = Account::from_pickle(copy(&candidate.account)?);
        let bundle = peer
            .bundle
            .as_ref()
            .ok_or_else(|| anyhow!("missing peer bundle"))?;
        let session = account.create_outbound_session(
            SessionConfig::version_1(),
            curve(&bundle.identity_curve25519)?,
            key,
        )?;
        candidate.peers[index].sessions.push(session.pickle());
        candidate
            .claims
            .retain(|claim| !same_peer(&claim.peer, peer));
        self.commit(candidate)
    }

    pub fn has_session(&self, account_id: &str, device_id: &str) -> bool {
        !self.is_poisoned()
            && self.state.peers.iter().any(|p| {
                p.device.account_id == account_id
                    && p.device.device_id == device_id
                    && !p.sessions.is_empty()
            })
    }

    pub(super) fn check_peer(&self, peer: &crate::proto::devices::PublicDevice) -> Result<()> {
        validate_peer(peer)?;
        if let Some(existing) = self
            .state
            .peers
            .iter()
            .find(|p| p.device.device_id == peer.device_id)
        {
            ensure!(
                existing.device == *peer,
                "peer account/key pin is immutable"
            );
        }
        if peer.device_id == self.state.device_id {
            ensure!(
                self.state.account_id.as_deref() == Some(peer.account_id.as_str())
                    && peer.bundle.as_ref() == Some(&self.bundle),
                "local device identity mismatch"
            );
        }
        Ok(())
    }
}

pub(in crate::crypto::store) fn pin(
    state: &mut Snapshot,
    peer: &crate::proto::devices::PublicDevice,
) -> Result<usize> {
    if let Some(index) = state
        .peers
        .iter()
        .position(|p| p.device.device_id == peer.device_id)
    {
        ensure!(
            state.peers[index].device == *peer,
            "peer account/key pin is immutable"
        );
        return Ok(index);
    }
    ensure!(state.peers.len() < MAX_PEERS, "peer capacity reached");
    state.peers.push(Peer {
        device: peer.clone(),
        sessions: Vec::new(),
    });
    Ok(state.peers.len() - 1)
}

pub(in crate::crypto::store) fn validate_peer(
    peer: &crate::proto::devices::PublicDevice,
) -> Result<()> {
    uuid(&peer.account_id)?;
    ensure!(
        peer.device_id.len() == 64
            && peer
                .device_id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)),
        "invalid peer device id"
    );
    let bundle = peer
        .bundle
        .as_ref()
        .ok_or_else(|| anyhow!("missing peer bundle"))?;
    ensure!(
        bundle.identity_ed25519.len() == 32,
        "invalid peer Ed25519 key length"
    );
    curve(&bundle.identity_curve25519)?;
    Ok(())
}

pub(in crate::crypto::store) fn same_peer(
    a: &crate::proto::devices::PublicDevice,
    b: &crate::proto::devices::PublicDevice,
) -> bool {
    a.account_id == b.account_id && a.device_id == b.device_id
}
