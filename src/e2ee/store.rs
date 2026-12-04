//! Transactional Olm state and authenticated application messages.
//!
//! Directory key pinning is TOFU within this store, not SAS or cross-signing.

use std::{
    cell::Cell,
    path::Path,
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use vodozemac::{
    Curve25519PublicKey,
    olm::{
        Account, AccountPickle, OlmMessage as CipherMessage, Session, SessionConfig, SessionPickle,
    },
};
use zeroize::Zeroizing;

use super::disk::Disk;
use crate::{identity::Identity, net::wire};

const ALGORITHM: &str = "ln.encryption.olm.v1";
const RETRY_MS: i64 = 604_800_000;
const MAX_PEERS: usize = 1024;
const MAX_SESSIONS: usize = 16;
const MAX_PRIVATE_PREKEYS: usize = 1000; // Below vodozemac 0.12's 5,000-key eviction threshold.
const MAX_RECORDS: usize = 50_000;

/// Authenticated logical direct message. Device fanout preserves `message_id`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OlmMessage {
    pub message_id: String,
    pub sender_account_id: String,
    pub sender_device_id: String,
    pub recipient_account_id: String,
    pub recipient_device_id: String,
    pub content: String,
    pub timestamp: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    version: u32,
    #[serde(flatten)]
    message: OlmMessage,
}

#[derive(Serialize, Deserialize)]
struct Peer {
    device: wire::PublicDevice,
    sessions: Vec<SessionPickle>,
}

#[derive(Serialize, Deserialize)]
struct Sent {
    message: OlmMessage,
    request: wire::ToDeviceRequest,
    created_at: i64,
    confirmed: bool,
}

#[derive(Serialize, Deserialize)]
struct Claim {
    peer: wire::PublicDevice,
    request: wire::DeviceRequest,
    created_at: i64,
}

#[derive(Serialize, Deserialize)]
struct Delivery {
    id: String,
    digest: Vec<u8>,
}

#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    device_id: String,
    account_id: Option<String>,
    account: AccountPickle,
    next_prekey: u64,
    peers: Vec<Peer>,
    sends: Vec<Sent>,
    claims: Vec<Claim>,
    deliveries: Vec<Delivery>,
    history: Vec<OlmMessage>,
    /// Highest effective retry time whose observation was durably checkpointed.
    #[serde(default)]
    retry_high_water: i64,
}

/// A single-writer, encrypted Olm store. Every mutation commits before returning.
///
/// A persistence error poisons this instance. Drop/reopen it before further crypto
/// operations: a rename may have succeeded even when directory fsync failed.
pub struct OlmStore {
    disk: Disk,
    state: Snapshot,
    bundle: wire::DeviceBundle,
    clock: Clock,
}

struct Clock {
    started: Instant,
    high_water: Cell<i64>,
    durable_high_water: Cell<i64>,
    last_wall: Cell<i64>,
    last_tick: Cell<u64>,
    #[cfg(any(debug_assertions, test))]
    wall_override: Cell<Option<i64>>,
    #[cfg(test)]
    elapsed_override: Cell<Option<u64>>,
}

impl Clock {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            high_water: Cell::new(0),
            durable_high_water: Cell::new(0),
            last_wall: Cell::new(0),
            last_tick: Cell::new(0),
            #[cfg(any(debug_assertions, test))]
            wall_override: Cell::new(None),
            #[cfg(test)]
            elapsed_override: Cell::new(None),
        }
    }

    fn sample(&self) -> Result<(i64, u64)> {
        let wall = now()?;
        #[cfg(any(debug_assertions, test))]
        let wall = self.wall_override.get().unwrap_or(wall);
        let elapsed = u64::try_from(self.started.elapsed().as_millis())?;
        #[cfg(test)]
        let elapsed = self.elapsed_override.get().unwrap_or(elapsed);
        Ok((wall, elapsed))
    }
}

impl OlmStore {
    /// Open a snapshot FILE, scoped to an unlocked AUTH identity and gateway.
    /// Existing corrupt/inaccessible files are errors, never new accounts.
    pub fn open(path: impl AsRef<Path>, identity: &Identity, scope: &str) -> Result<Self> {
        Self::open_disk(Disk::open(path.as_ref(), identity, scope)?, identity)
    }

    fn open_disk(disk: Disk, identity: &Identity) -> Result<Self> {
        Self::open_clock(disk, identity, Clock::new())
    }

    fn open_clock(disk: Disk, identity: &Identity, clock: Clock) -> Result<Self> {
        let (wall, tick) = clock.sample()?;
        let state = if let Some(bytes) = disk.read()? {
            serde_json::from_slice::<Snapshot>(&bytes).context("decode Olm snapshot")?
        } else {
            let state = Snapshot {
                version: 1,
                device_id: identity.pubkey_hex.clone(),
                account_id: None,
                account: Account::new().pickle(),
                next_prekey: 1,
                peers: Vec::new(),
                sends: Vec::new(),
                claims: Vec::new(),
                deliveries: Vec::new(),
                history: Vec::new(),
                retry_high_water: wall,
            };
            disk.persist(&Zeroizing::new(serde_json::to_vec(&state)?))?;
            state
        };
        ensure!(
            state.version == 1 && state.device_id == identity.pubkey_hex,
            "Olm store version/identity mismatch"
        );
        ensure!(
            state.peers.len() <= MAX_PEERS
                && state
                    .peers
                    .iter()
                    .all(|peer| peer.sessions.len() <= MAX_SESSIONS),
            "invalid Olm session bounds"
        );
        let account = Account::from_pickle(copy(&state.account)?);
        let bundle = wire::DeviceBundle {
            identity_ed25519: account.ed25519_key().as_bytes().to_vec(),
            identity_curve25519: account.curve25519_key().as_bytes().to_vec(),
        };
        // Old v1 snapshots have no clock checkpoint. At minimum, never accept a
        // wall clock earlier than any request creation time already on disk.
        let floor = state
            .sends
            .iter()
            .map(|s| s.created_at)
            .chain(state.claims.iter().map(|c| c.created_at))
            .fold(state.retry_high_water, i64::max);
        ensure!(
            wall >= floor,
            "retry clock rolled back; correct clock before reopening"
        );
        clock.high_water.set(wall);
        clock.durable_high_water.set(state.retry_high_water);
        clock.last_wall.set(wall);
        clock.last_tick.set(tick);
        let store = Self {
            disk,
            state,
            bundle,
            clock,
        };
        store.checkpoint_time(wall)?;
        Ok(store)
    }

    /// Per-instance wall-clock override for debug integration tests only. This
    /// changes neither persisted request ages nor the retry guard's clock memory.
    #[cfg(any(debug_assertions, test))]
    pub fn set_test_time(&mut self, millis: Option<i64>) {
        self.clock.wall_override.set(millis);
    }

    /// Fatal persistence or observed clock-rollback state; drop/reopen required.
    /// Malformed peer/ciphertext/capacity errors alone do not poison the handle.
    pub fn is_poisoned(&self) -> bool {
        self.disk.poisoned.get()
    }

    /// Check a durably recorded original SEND/CLAIM immediately before each wire
    /// transmission, including previously queued/cached work. Never refresh its
    /// UUID, body or creation time. Expiry/high-water observations commit first.
    pub fn check_retry(&mut self, request_id: &str) -> Result<()> {
        self.bound()?;
        uuid(request_id)?;
        let created = if let Some(send) = self
            .state
            .sends
            .iter()
            .find(|s| s.request.request_id == request_id)
        {
            ensure!(!send.confirmed, "send is already confirmed");
            send.created_at
        } else {
            self.state
                .claims
                .iter()
                .find(|c| c.request.request_id == request_id)
                .ok_or_else(|| anyhow!("unknown send/claim request"))?
                .created_at
        };
        let current = self.observe_time()?;
        self.checkpoint_time(current)?;
        ensure!(
            eligible(created, current),
            "uncertain request expired; automatic retry forbidden"
        );
        Ok(())
    }

    /// The immutable public Olm identity bundle (not AUTH keys/private pickles).
    pub fn bundle(&self) -> wire::DeviceBundle {
        self.bundle.clone()
    }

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
    pub fn generate_prekeys(&mut self, count: usize) -> Result<Vec<wire::PublicPrekey>> {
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
            keys.push(wire::PublicPrekey {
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
    pub fn pending_claim(&mut self, peer: &wire::PublicDevice) -> Result<wire::DeviceRequest> {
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
        let request = wire::DeviceRequest {
            request_id: uuid::Uuid::new_v4().to_string(),
            body: Some(wire::device_request::Body::ClaimPrekey(
                wire::DeviceClaimPrekey {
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
    pub fn claims(&self) -> Vec<wire::DeviceRequest> {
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
        peer: &wire::PublicDevice,
        prekey: Option<&wire::PublicPrekey>,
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

    /// Encrypt once, persist the exact request and sent history, then return it.
    /// Reusing a logical ID/target with different content is an error.
    pub fn prepare(
        &mut self,
        sender_account: &str,
        peer: &wire::PublicDevice,
        message_id: &str,
        content: &str,
        timestamp: i64,
    ) -> Result<wire::ToDeviceRequest> {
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
        peers: &[wire::PublicDevice],
        message_id: &str,
        content: &str,
        timestamp: i64,
    ) -> Result<Vec<wire::ToDeviceRequest>> {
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

    /// Authenticate/decrypt and commit ratchet, delivery/logical dedup and history
    /// together. Only a successful return (including `None`) is safe to ACK.
    pub fn receive(
        &mut self,
        own_account: &str,
        envelope: &wire::ToDeviceEnvelope,
        peer: &wire::PublicDevice,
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

    /// Exact unconfirmed sends still eligible for seven-day bounded retry.
    /// Expired sends remain durable and are never automatically re-encrypted.
    pub fn pending(&self) -> Vec<wire::ToDeviceRequest> {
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

    /// Durable sent/received history, one record per logical message.
    pub fn history(&self) -> Vec<OlmMessage> {
        self.state.history.clone()
    }

    fn ready(&self) -> Result<()> {
        ensure!(
            !self.is_poisoned(),
            "Olm store is poisoned; reopen required"
        );
        Ok(())
    }

    fn bound(&self) -> Result<&str> {
        self.ready()?;
        self.state
            .account_id
            .as_deref()
            .ok_or_else(|| anyhow!("Olm store must be bound to registered account"))
    }

    fn check_peer(&self, peer: &wire::PublicDevice) -> Result<()> {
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

    fn candidate(&self) -> Result<Snapshot> {
        self.ready()?;
        let mut candidate: Snapshot = copy(&self.state)?;
        candidate.retry_high_water = self.clock.high_water.get();
        Ok(candidate)
    }

    fn commit(&mut self, mut candidate: Snapshot) -> Result<()> {
        candidate.retry_high_water = candidate.retry_high_water.max(self.clock.high_water.get());
        let bytes = Zeroizing::new(serde_json::to_vec(&candidate)?);
        self.disk.persist(&bytes)?;
        self.clock
            .durable_high_water
            .set(candidate.retry_high_water);
        self.state = candidate;
        Ok(())
    }

    // Cell is deliberately limited to clock metadata and disk poison. The store
    // remains Send (not Sync); shared-read retry accessors can checkpoint time
    // without changing public signatures or exposing uncommitted crypto state.
    fn observe_time(&self) -> Result<i64> {
        self.ready()?;
        let (wall, tick) = match self.clock.sample() {
            Ok(sample) => sample,
            Err(error) => {
                self.disk.poisoned.set(true);
                return Err(error);
            }
        };
        if wall < self.clock.last_wall.get() || tick < self.clock.last_tick.get() {
            self.disk.poisoned.set(true);
            bail!("retry clock rolled back; correct clock and reopen required");
        }
        let delta = i64::try_from(tick - self.clock.last_tick.get())?;
        let current = wall.max(
            self.clock
                .high_water
                .get()
                .checked_add(delta)
                .ok_or_else(|| anyhow!("retry clock overflow"))?,
        );
        self.clock.high_water.set(current);
        self.clock.last_wall.set(wall);
        self.clock.last_tick.set(tick);
        Ok(current)
    }

    fn checkpoint_time(&self, current: i64) -> Result<()> {
        self.ready()?;
        if current > self.clock.durable_high_water.get() {
            let mut candidate = self.candidate()?;
            candidate.retry_high_water = current;
            self.disk
                .persist(&Zeroizing::new(serde_json::to_vec(&candidate)?))?;
            self.clock.durable_high_water.set(current);
        }
        Ok(())
    }

    fn retry_checkpoint(&self) -> Result<i64> {
        let current = self.observe_time()?;
        self.checkpoint_time(current)?;
        Ok(current)
    }
}

// This helper changes only a disposable candidate; it never writes or exposes
// requests outside the enclosing all-target transaction.
fn prepare_candidate(
    candidate: &mut Snapshot,
    sender_account: &str,
    peer: &wire::PublicDevice,
    message_id: &str,
    content: &str,
    timestamp: i64,
    created_at: i64,
) -> Result<(wire::ToDeviceRequest, bool)> {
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
    let request = wire::ToDeviceRequest {
        request_id: uuid::Uuid::new_v4().to_string(),
        body: Some(wire::to_device_request::Body::Send(wire::ToDeviceSend {
            recipient_account_id: peer.account_id.clone(),
            recipient_device_id: peer.device_id.clone(),
            algorithm: ALGORITHM.to_owned(),
            message_type: u32::try_from(message_type)?,
            ciphertext,
        })),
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

fn copy<T: Serialize + DeserializeOwned>(value: &T) -> Result<T> {
    let bytes = Zeroizing::new(serde_json::to_vec(value)?);
    Ok(serde_json::from_slice(&bytes)?)
}

fn pin(state: &mut Snapshot, peer: &wire::PublicDevice) -> Result<usize> {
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

fn validate_peer(peer: &wire::PublicDevice) -> Result<()> {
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

fn curve(bytes: &[u8]) -> Result<Curve25519PublicKey> {
    let array: [u8; 32] = bytes
        .try_into()
        .map_err(|_| anyhow!("invalid Curve25519 key length"))?;
    Ok(Curve25519PublicKey::from(array))
}

fn uuid(text: &str) -> Result<()> {
    ensure!(
        uuid::Uuid::parse_str(text).is_ok_and(|u| u.hyphenated().to_string() == text),
        "invalid canonical UUID"
    );
    Ok(())
}

fn same_peer(a: &wire::PublicDevice, b: &wire::PublicDevice) -> bool {
    a.account_id == b.account_id && a.device_id == b.device_id
}

fn same_logical(a: &OlmMessage, b: &OlmMessage) -> bool {
    a.message_id == b.message_id
        && a.sender_account_id == b.sender_account_id
        && a.sender_device_id == b.sender_device_id
        && a.recipient_account_id == b.recipient_account_id
        && a.content == b.content
        && a.timestamp == b.timestamp
}

fn now() -> Result<i64> {
    Ok(i64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

fn eligible(created_at: i64, now: i64) -> bool {
    now >= created_at && now - created_at <= RETRY_MS
}

#[cfg(test)]
#[path = "../../tests/unit/e2ee_review.rs"]
mod review_tests;
