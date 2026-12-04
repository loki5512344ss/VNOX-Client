pub mod account;
pub mod forum;
pub mod framing;
pub mod handshake;
mod internal;
mod olm;
pub mod payloads;
pub mod phase1;
mod session;
pub mod transport;
pub mod trust;
mod types;
pub mod voice;
pub mod wire;

pub use trust::{TransportError, TrustProblem, TrustStore};
pub use types::{
    ChatMsg, FriendInfo, GuildInfo, MemberInfo, NetCommand, NetEvent, PresenceInfo,
    WebhookManagementResult, WebhookOperation,
};

use std::sync::Arc;
use std::sync::Mutex;
use tokio::sync::mpsc;

use crate::identity::Identity;

// ─── Handle ──────────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct NetHandle {
    cmd_tx: mpsc::Sender<NetCommand>,
    event_rx: Arc<Mutex<mpsc::Receiver<NetEvent>>>,
    trust: trust::TrustStore,
}

impl NetHandle {
    pub async fn send(&self, cmd: NetCommand) {
        let _ = self.cmd_tx.send(cmd).await;
    }
    /// Server trust decisions (pinned fingerprints). Share it with the UI.
    pub fn trust(&self) -> &trust::TrustStore {
        &self.trust
    }
    pub fn try_recv(&self) -> Option<NetEvent> {
        self.event_rx.try_lock().ok()?.try_recv().ok()
    }
}

/// Spawn the network task with the persistent trust store.
pub fn spawn(identity: Identity) -> NetHandle {
    spawn_with_trust(identity, trust::TrustStore::load_default())
}

/// Spawn with an explicit trust store (tests, headless tools).
pub fn spawn_with_trust(identity: Identity, trust: trust::TrustStore) -> NetHandle {
    spawn_inner(identity, trust, None)
}

/// Spawn using a caller-provided identity-bound Central proof, without persistent enrollment.
/// The gateway remains the issuer-signature authority; expired proofs stop reconnect attempts.
pub fn spawn_with_admission(
    identity: Identity,
    trust: trust::TrustStore,
    proof: Vec<u8>,
) -> NetHandle {
    spawn_inner(identity, trust, Some(proof))
}

pub(crate) struct SessionOptions {
    pub trust: trust::TrustStore,
    pub admission_proof: Option<Vec<u8>>,
    pub olm_state_dir: Option<std::path::PathBuf>,
    #[cfg(debug_assertions)]
    pub olm_test_observer: Option<Arc<dyn Fn(OlmTestEvent) -> bool + Send + Sync>>,
}

/// Debug-build fixture observation. Callbacks must not block. Outgoing return
/// values are ignored; false on a correlated incoming result simulates its loss.
#[cfg(debug_assertions)]
#[derive(Clone)]
pub enum OlmTestEvent {
    Outgoing(wire::ToDeviceRequest),
    Incoming(wire::ToDeviceResult),
}

/// Per-handle admission, trust and encrypted local state. No process environment is changed.
pub struct NetOptions {
    pub trust: TrustStore,
    pub admission_proof: Option<Vec<u8>>,
    pub olm_state_dir: Option<std::path::PathBuf>,
    #[cfg(debug_assertions)]
    pub olm_test_observer: Option<Arc<dyn Fn(OlmTestEvent) -> bool + Send + Sync>>,
}

/// Spawn with an explicit independent encrypted-state directory.
pub fn spawn_with_options(identity: Identity, options: NetOptions) -> NetHandle {
    spawn_options(
        identity,
        SessionOptions {
            trust: options.trust,
            admission_proof: options.admission_proof,
            olm_state_dir: options.olm_state_dir,
            #[cfg(debug_assertions)]
            olm_test_observer: options.olm_test_observer,
        },
    )
}

fn spawn_inner(
    identity: Identity,
    trust: trust::TrustStore,
    admission_proof: Option<Vec<u8>>,
) -> NetHandle {
    spawn_options(
        identity,
        SessionOptions {
            trust,
            admission_proof,
            olm_state_dir: None,
            #[cfg(debug_assertions)]
            olm_test_observer: None,
        },
    )
}

fn spawn_options(identity: Identity, options: SessionOptions) -> NetHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<NetCommand>(64);
    let (event_tx, event_rx) = mpsc::channel::<NetEvent>(256);
    let trust = options.trust.clone();
    tokio::spawn(session::net_task(identity, options, cmd_rx, event_tx));
    NetHandle {
        cmd_tx,
        event_rx: Arc::new(Mutex::new(event_rx)),
        trust,
    }
}
