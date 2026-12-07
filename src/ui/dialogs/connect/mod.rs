//! Successful server preference and account-gated restoration. Contains no credentials.
pub mod model;
use crate::AppState;
use crate::proto::types::NetCommand;
use crate::ui::state::ConnState;
use serde::{Deserialize, Serialize};
use vnox_client::util::platform::paths;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    #[serde(skip)]
    pub feedback: crate::ui::nav::feedback::FeedbackState,
    last_server: Option<String>,
    auto_reconnect: bool,
    manually_disconnected: bool,
    #[serde(skip)]
    pending: Option<String>,
    #[serde(skip)]
    pub authentication_required: bool,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            feedback: Default::default(),
            last_server: None,
            auto_reconnect: true,
            manually_disconnected: false,
            pending: None,
            authentication_required: false,
        }
    }
}
impl Preferences {
    fn restore_target(&self, authenticated: bool) -> Option<String> {
        (authenticated && self.auto_reconnect && !self.manually_disconnected)
            .then(|| self.last_server.clone())
            .flatten()
    }
    fn successful(&mut self) {
        if let Some(address) = self.pending.take() {
            self.last_server = Some(address);
            self.manually_disconnected = false;
        }
    }
}
fn path() -> std::path::PathBuf {
    paths::config_dir()
        .unwrap_or_else(|| ".".into())
        .join("vnox/connection.json")
}
pub fn load(ui: &mut crate::ui::state::UiState) {
    ui.connection = std::fs::read(path())
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Preferences>(&bytes).ok())
        .unwrap_or_default();
    // Never let an edited/corrupted file bypass the same target parser as transport.
    ui.connection.last_server = ui
        .connection
        .last_server
        .as_deref()
        .and_then(|address| crate::net::trust::parse_address(address).ok())
        .map(|a| a.key);
    ui.auto_reconnect = ui.connection.auto_reconnect;
    if let Some(address) = &ui.connection.last_server {
        ui.connect_input = address.clone();
    }
}
fn save(ui: &crate::ui::state::UiState) {
    let result = (|| -> anyhow::Result<()> {
        let path = path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut prefs = ui.connection.clone();
        prefs.auto_reconnect = ui.auto_reconnect;
        let temporary = path.with_extension("json.tmp");
        std::fs::write(&temporary, serde_json::to_vec_pretty(&prefs)?)?;
        std::fs::rename(temporary, path)?;
        Ok(())
    })();
    if let Err(error) = result {
        tracing::warn!(%error, "could not save connection preferences");
    }
}
pub fn set_auto_reconnect(state: &mut AppState, value: bool) {
    state.ui.auto_reconnect = value;
    state.ui.connection.auto_reconnect = value;
    save(&state.ui);
}
pub fn disconnect(state: &mut AppState) {
    crate::ui::home::olm::cache_olm_drafts(&mut state.ui);
    state.ui.connection.manually_disconnected = true;
    state.ui.connection.pending = None;
    save(&state.ui);
}
pub fn connected(state: &mut AppState) {
    state.ui.connection.successful();
    save(&state.ui);
}
pub(crate) fn accepts_connected(
    ui: &crate::ui::state::UiState,
    gateway: &str,
    restored: bool,
) -> bool {
    if !ui
        .olm_scope
        .as_ref()
        .is_some_and(|(current, _)| current == gateway)
    {
        return false;
    }
    match ui.connection.pending.as_deref() {
        Some(pending) => pending == gateway,
        None => {
            restored
                && !ui.connection.manually_disconnected
                && ui.connection.last_server.as_deref() == Some(gateway)
        }
    }
}
pub fn restore(state: &mut AppState, authenticated: bool) {
    if !matches!(state.ui.conn, ConnState::Disconnected) {
        return;
    }
    if let Some(address) = state.ui.connection.restore_target(authenticated) {
        connect(state, address);
    }
}
pub fn connect(state: &mut AppState, address: String) {
    let address = match crate::net::trust::parse_address(&address) {
        Ok(address) => address.key,
        Err(error) => {
            state.ui.status_msg = Some(error.to_string().into());
            return;
        }
    };
    crate::ui::home::olm::begin_olm_scope(
        &mut state.ui,
        address.clone(),
        state.identity.pubkey_hex.clone(),
    );
    if let Err(error) = crate::ui::home::send::persistence::open(&mut state.ui, &state.identity) {
        tracing::error!(%error, "could not restore pending encrypted messages");
        state.ui.dm_error =
            Some("Could not open the saved encrypted messages. Sending is stopped.".into());
        return;
    }
    state.ui.connection.pending = Some(address.clone());
    state.ui.connection.authentication_required = false;
    state.ui.conn = ConnState::Connecting;
    state.ui.connect_input = address.clone();
    state.ui.status_msg = Some("Connecting…".into());
    let auto_reconnect = state.ui.auto_reconnect;
    let net = state.net.clone();
    tokio::spawn(async move {
        net.send(NetCommand::Connect {
            address,
            auto_reconnect,
        })
        .await;
    });
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui__connection__tests.rs"]
mod tests;
