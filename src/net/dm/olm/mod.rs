//! Bounded durable Olm lifecycle driven by the existing authenticated session loop.
mod delivery;
mod device;
mod flow;
mod lifecycle;

use std::{
    collections::VecDeque,
    path::Path,
    time::{Duration, Instant},
};

use crate::proto::types::{OlmDeliveryState, OlmSendFailure};
use crate::{
    crypto::identity::Identity,
    crypto::store::{OlmMessage, OlmStore},
};
use anyhow::{Result, ensure};

const MAX_JOBS: usize = 64;
const MAX_DEVICES: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_secs(2);
const REFILL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub(crate) enum Request {
    Device(crate::proto::devices::DeviceRequest),
    Delivery(crate::proto::devices::ToDeviceRequest),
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
    Failed {
        account: String,
        id: String,
        reason: OlmSendFailure,
    },
    State {
        account: String,
        id: String,
        state: OlmDeliveryState,
    },
    IdentityChanged {
        expected: crate::proto::devices::PublicDevice,
        replacement: crate::proto::devices::PublicDevice,
    },
    TrustResult {
        device: crate::proto::devices::PublicDevice,
        accepted: bool,
    },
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
    peers: Vec<crate::proto::devices::PublicDevice>,
    next: usize,
}

enum Purpose {
    Register,
    Count,
    Publish,
    Directory(Job),
    Recover(crate::proto::devices::DeviceRequest),
    Claim {
        peer: crate::proto::devices::PublicDevice,
        fanout: Option<Fanout>,
    },
    Send,
    Pull,
    Receive {
        account: String,
        envelopes: Vec<crate::proto::devices::ToDeviceEnvelope>,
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
    // Identities only: retain terminal work after a response consumes its Job.
    terminal_jobs: Vec<(String, String)>,
    next_poll: Instant,
    next_refill: Instant,
    blocked: std::collections::HashMap<
        String,
        (
            crate::proto::devices::PublicDevice,
            crate::proto::devices::PublicDevice,
        ),
    >,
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
            terminal_jobs: Vec::new(),
            next_poll: Instant::now(),
            next_refill: Instant::now(),
            blocked: std::collections::HashMap::new(),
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
            crate::proto::devices::device_request::Body::Register(
                crate::proto::devices::DeviceRegister {
                    bundle: Some(self.store.bundle()),
                },
            ),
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
        ensure!(self.is_ready(), OlmSendFailure::NotReady);
        ensure!(
            canonical_uuid(account) && canonical_uuid(id),
            OlmSendFailure::InvalidRecipient
        );
        ensure!(
            !content.trim().is_empty() && content.len() <= 8_192,
            OlmSendFailure::TooLarge
        );
        ensure!(self.queued_jobs() < MAX_JOBS, OlmSendFailure::QueueFull);
        ensure!(
            !self.account_blocked(account),
            OlmSendFailure::IdentityChanged
        );
        self.jobs.push_back(Job {
            account: account.into(),
            id: id.into(),
            content: content.into(),
            timestamp,
        });
        self.tick(now)
    }
}

fn canonical_uuid(value: &str) -> bool {
    uuid::Uuid::parse_str(value).is_ok_and(|id| !id.is_nil() && id.to_string() == value)
}

#[cfg(all(test, debug_assertions))]
#[path = "../../../../tests/unit/olm/terminal/tests.rs"]
mod terminal_tests;

#[cfg(all(test, debug_assertions))]
#[path = "../../../../tests/unit/olm/retention/tests/mod.rs"]
mod retention_tests;

fn valid_device(peer: &crate::proto::devices::PublicDevice, account: &str) -> bool {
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
