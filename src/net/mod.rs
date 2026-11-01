pub mod account;
pub mod forum;
pub mod framing;
pub mod handshake;
mod internal;
pub mod payloads;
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
    let (cmd_tx, cmd_rx) = mpsc::channel::<NetCommand>(64);
    let (event_tx, event_rx) = mpsc::channel::<NetEvent>(256);
    tokio::spawn(session::net_task(identity, trust.clone(), cmd_rx, event_tx));
    NetHandle {
        cmd_tx,
        event_rx: Arc::new(Mutex::new(event_rx)),
        trust,
    }
}
