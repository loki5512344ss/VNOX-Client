//! Bounded durable Olm lifecycle driven by the existing authenticated session loop.
mod responses;

use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};

use crate::{
    e2ee::{OlmMessage, OlmStore},
    identity::Identity,
    net::wire,
};
use anyhow::{Result, ensure};

const MAX_JOBS: usize = 64;
const MAX_DEVICES: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_secs(2);
const REFILL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub(crate) enum Request {
    Device(wire::DeviceRequest),
    Delivery(wire::ToDeviceRequest),
}

impl Request {
    pub(crate) fn id(&self) -> &str {
        match self {
            Self::Device(value) => &value.request_id,
            Self::Delivery(value) => &value.request_id,
        }
    }
}

#[derive(Debug)]
pub(crate) enum Action {
    Request(Request),
    Ready(String),
    Unavailable,
    Message(OlmMessage),
    Warning(String),
}

#[derive(Clone)]
struct Job {
    account: String,
    id: String,
    content: String,
    timestamp: i64,
}

struct Fanout {
    job: Job,
    peers: Vec<wire::PublicDevice>,
    next: usize,
}

enum Purpose {
    Register,
    Count,
    Publish,
    Directory(Job),
    Recover(wire::DeviceRequest),
    Claim {
        peer: wire::PublicDevice,
        fanout: Option<Fanout>,
    },
    Send,
    Pull,
    Receive {
        account: String,
        envelopes: Vec<wire::ToDeviceEnvelope>,
    },
    Ack,
}

struct Work {
    request: Request,
    purpose: Purpose,
}
struct Pending {
    work: Work,
    sent: Instant,
    retry_at: Option<Instant>,
    failures: u32,
}

pub(crate) struct Machine {
    store: OlmStore,
    device_id: String,
    account: Option<String>,
    ready: bool,
    pending: Option<Pending>,
    work: VecDeque<Work>,
    jobs: VecDeque<Job>,
    next_poll: Instant,
    next_refill: Instant,
}

impl Machine {
    pub(crate) fn open(path: &Path, identity: &Identity, scope: &str) -> Result<Self> {
        Ok(Self {
            store: OlmStore::open(path, identity, scope)?,
            device_id: identity.pubkey_hex.clone(),
            account: None,
            ready: false,
            pending: None,
            work: VecDeque::new(),
            jobs: VecDeque::new(),
            next_poll: Instant::now(),
            next_refill: Instant::now(),
        })
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.ready && !self.store.is_poisoned()
    }

    pub(crate) fn owns(&self, id: &str) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.work.request.id() == id)
    }

    pub(crate) fn owns_delivery(&self, id: &str) -> bool {
        self.pending.as_ref().is_some_and(|pending| {
            matches!(pending.work.request, Request::Delivery(_)) && pending.work.request.id() == id
        })
    }

    pub(crate) fn start(&mut self, now: Instant) -> Result<Vec<Action>> {
        ensure!(
            self.pending.is_none() && self.account.is_none(),
            "Olm lifecycle already started"
        );
        self.device(
            wire::device_request::Body::Register(wire::DeviceRegister {
                bundle: Some(self.store.bundle()),
            }),
            Purpose::Register,
        );
        self.tick(now)
    }

    pub(crate) fn send(
        &mut self,
        account: &str,
        id: &str,
        content: &str,
        timestamp: i64,
        now: Instant,
    ) -> Result<Vec<Action>> {
        ensure!(self.is_ready(), "encrypted messaging is not ready");
        ensure!(
            canonical_uuid(account) && canonical_uuid(id),
            "invalid encrypted message account or ID"
        );
        ensure!(
            !content.trim().is_empty() && content.len() <= 8_192,
            "encrypted message must contain 1..8192 bytes"
        );
        ensure!(
            self.jobs.len() < MAX_JOBS,
            "too many pending encrypted messages"
        );
        self.jobs.push_back(Job {
            account: account.into(),
            id: id.into(),
            content: content.into(),
            timestamp,
        });
        self.tick(now)
    }

    pub(crate) fn tick(&mut self, now: Instant) -> Result<Vec<Action>> {
        if let Some(request) = self
            .pending
            .as_ref()
            .filter(|pending| pending.retry_at.is_some_and(|deadline| now >= deadline))
            .map(|pending| pending.work.request.clone())
        {
            self.check_transmission(&request)?;
        }
        if let Some(pending) = self.pending.as_mut() {
            if let Some(deadline) = pending.retry_at {
                if now >= deadline {
                    pending.retry_at = None;
                    pending.sent = now;
                    return Ok(vec![Action::Request(pending.work.request.clone())]);
                }
            } else if now.saturating_duration_since(pending.sent) >= TIMEOUT {
                if matches!(pending.work.purpose, Purpose::Publish) {
                    self.pending = None;
                    self.next_refill = now + Duration::from_secs(2);
                    return Ok(vec![Action::Warning("encrypted prekey publication outcome is uncertain; checking count before generating fresh keys".into())]);
                }
                pending.failures = pending.failures.saturating_add(1);
                pending.retry_at = Some(now + retry_delay(pending.failures));
                return Ok(vec![Action::Warning(
                    "encrypted messaging request timed out; durable operation will retry".into(),
                )]);
            }
            return Ok(Vec::new());
        }
        if self.work.is_empty() && self.ready {
            // Poll before accepting more outgoing work so a busy sender still receives replies.
            if now >= self.next_poll {
                self.next_poll = now + POLL;
                self.delivery(
                    wire::to_device_request::Body::Pull(wire::ToDevicePull { limit: 16 }),
                    Purpose::Pull,
                );
            } else if now >= self.next_refill {
                self.next_refill = now + REFILL;
                self.device(
                    wire::device_request::Body::PrekeyCount(wire::DevicePrekeyCount {}),
                    Purpose::Count,
                );
            } else {
                self.recover();
                if self.work.is_empty()
                    && let Some(job) = self.jobs.pop_front()
                {
                    self.device(
                        wire::device_request::Body::List(wire::DeviceList {
                            account_id: job.account.clone(),
                        }),
                        Purpose::Directory(job),
                    );
                }
            }
        }
        if let Some(work) = self.work.pop_front() {
            let request = work.request.clone();
            self.check_transmission(&request)?;
            self.pending = Some(Pending {
                work,
                sent: now,
                retry_at: None,
                failures: 0,
            });
            return Ok(vec![Action::Request(request)]);
        }
        Ok(Vec::new())
    }

    pub(crate) fn check_transmission(&mut self, request: &Request) -> Result<()> {
        let durable = match request {
            Request::Device(request) => matches!(
                request.body,
                Some(wire::device_request::Body::ClaimPrekey(_))
            ),
            Request::Delivery(request) => {
                matches!(request.body, Some(wire::to_device_request::Body::Send(_)))
            }
        };
        if durable && let Err(error) = self.store.check_retry(request.id()) {
            self.stop();
            return Err(error.context("durable encrypted retry is no longer eligible; uncertain records retained for explicit recovery"));
        }
        Ok(())
    }

    fn device(&mut self, body: wire::device_request::Body, purpose: Purpose) {
        self.work.push_back(Work {
            request: Request::Device(wire::DeviceRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                body: Some(body),
            }),
            purpose,
        });
    }

    fn delivery(&mut self, body: wire::to_device_request::Body, purpose: Purpose) {
        self.work.push_back(Work {
            request: Request::Delivery(wire::ToDeviceRequest {
                request_id: uuid::Uuid::new_v4().to_string(),
                body: Some(body),
            }),
            purpose,
        });
    }

    fn prepare(&mut self, mut fanout: Fanout, actions: &mut Vec<Action>) -> Result<()> {
        while let Some(peer) = fanout.peers.get(fanout.next) {
            if !self.store.has_session(&peer.account_id, &peer.device_id) {
                let request = self.store.pending_claim(peer)?;
                self.work.push_back(Work {
                    request: Request::Device(request),
                    purpose: Purpose::Claim {
                        peer: peer.clone(),
                        fanout: Some(fanout),
                    },
                });
                return Ok(());
            }
            self.store.ensure_session(peer, None)?;
            fanout.next += 1;
        }
        let job = fanout.job;
        let own = self
            .account
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Olm account is unbound"))?;
        self.store
            .prepare_fanout(own, &fanout.peers, &job.id, &job.content, job.timestamp)?;
        if let Some(message) = self.store.history().into_iter().find(|message| {
            message.message_id == job.id && message.recipient_account_id == job.account
        }) {
            actions.push(Action::Message(message));
        }
        Ok(())
    }

    fn recover(&mut self) {
        // Refill after each bounded window drains. Confirmed sends/claims disappear
        // from the durable accessors, so later windows cannot be starved or replayed.
        let mut ids = std::collections::HashSet::new();
        for claim in self.store.claims() {
            if self.work.len() >= MAX_JOBS {
                break;
            }
            if !ids.insert(claim.request_id.clone()) {
                continue;
            }
            if let Some(wire::device_request::Body::ClaimPrekey(target)) = claim.body.as_ref() {
                self.device(
                    wire::device_request::Body::List(wire::DeviceList {
                        account_id: target.account_id.clone(),
                    }),
                    Purpose::Recover(claim),
                );
            }
        }
        for request in self.store.pending() {
            if self.work.len() >= MAX_JOBS {
                break;
            }
            if ids.insert(request.request_id.clone()) {
                self.work.push_back(Work {
                    request: Request::Delivery(request),
                    purpose: Purpose::Send,
                });
            }
        }
    }

    fn application_error(&mut self, error: wire::Phase1Error, now: Instant) -> Result<Vec<Action>> {
        ensure!(
            wire::Phase1ErrorCode::try_from(error.code).is_ok() && error.code != 0,
            "invalid Phase 1 error code"
        );
        if matches!(
            wire::Phase1ErrorCode::try_from(error.code),
            Ok(wire::Phase1ErrorCode::CapabilityRequired
                | wire::Phase1ErrorCode::Unauthorized
                | wire::Phase1ErrorCode::Forbidden
                | wire::Phase1ErrorCode::Conflict
                | wire::Phase1ErrorCode::InvalidRequest)
        ) {
            self.ready = false;
            self.pending = None;
            self.work.clear();
            self.jobs.clear();
            return Ok(vec![
                Action::Unavailable,
                Action::Warning(format!(
                    "encrypted messaging stopped (gateway error {})",
                    error.code
                )),
            ]);
        }
        let pending = self
            .pending
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("unexpected encrypted messaging error"))?;
        pending.failures = pending.failures.saturating_add(1);
        if matches!(pending.work.purpose, Purpose::Publish) {
            // Publish is not idempotent: never replay potentially consumed key material.
            self.pending = None;
            self.next_refill = now + REFILL;
            self.next_poll = now + POLL;
        } else {
            pending.retry_at = Some(now + retry_delay(pending.failures));
        }
        Ok(vec![Action::Warning(format!(
            "encrypted messaging delayed (gateway error {}); retrying with backoff",
            error.code
        ))])
    }

    /// Stop cryptographic work on an invalid response while keeping the ordinary session usable.
    pub(crate) fn stop(&mut self) {
        self.ready = false;
        self.pending = None;
        self.work.clear();
        self.jobs.clear();
    }
}

fn canonical_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

#[cfg(all(test, debug_assertions))]
mod retention_tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/olm_retention.rs"
    ));
}

fn valid_device(peer: &wire::PublicDevice, account: &str) -> bool {
    peer.account_id == account
        && canonical_uuid(account)
        && peer.device_id.len() == 64
        && peer
            .device_id
            .bytes()
            .all(|value| value.is_ascii_digit() || (b'a'..=b'f').contains(&value))
        && peer.bundle.as_ref().is_some_and(|bundle| {
            bundle.identity_ed25519.len() == 32 && bundle.identity_curve25519.len() == 32
        })
}

fn retry_delay(failures: u32) -> Duration {
    Duration::from_secs(1u64 << failures.min(6))
}
