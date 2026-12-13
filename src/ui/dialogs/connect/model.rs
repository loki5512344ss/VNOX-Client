use crate::ui::state::{ConnState, UiState};
use slint::{ComponentHandle, SharedString};
type MainWindow = crate::ui::slint::MainWindow;
type BookmarkItem = crate::ui::slint::BookmarkItem;
use crate::ui::app::bridge::model::replace_model;
pub(in crate::ui) fn sync_connect(window: &MainWindow, state: &UiState) {
    let (kind, text) = state
        .connection
        .feedback
        .presentation(std::time::Instant::now());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_connection_kind(kind.into());
    window
        .global::<crate::ui::slint::SessionState>()
        .set_connection_text(text.into());
    let bookmarks: Vec<BookmarkItem> = state
        .bookmarks
        .iter()
        .map(|bm| BookmarkItem {
            name: SharedString::from(bm.label.as_str()),
            address: SharedString::from(bm.address.as_str()),
            initials: crate::ui::app::bridge::model::initials(&bm.label),
        })
        .collect();
    replace_model(
        window
            .global::<crate::ui::slint::SessionState>()
            .get_bookmarks(),
        bookmarks,
        |model| {
            window
                .global::<crate::ui::slint::SessionState>()
                .set_bookmarks(model)
        },
    );
    window
        .global::<crate::ui::slint::SessionState>()
        .set_status_text(SharedString::from(
            state
                .status_msg
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
        ));
    window
        .global::<crate::ui::slint::SessionState>()
        .set_connecting(matches!(
            state.conn,
            ConnState::Connecting | ConnState::Reconnecting { .. }
        ));
    window
        .global::<crate::ui::slint::SessionState>()
        .set_auto_reconnect(state.auto_reconnect);
    {
        let (known, embedded) = match state.embedded_central {
            Some(value) => (true, value),
            None => (false, false),
        };
        window
            .global::<crate::ui::slint::SessionState>()
            .set_invite_available(vnox_client::net::invite::invite_ui_offered(known, embedded));
    }
    window
        .global::<crate::ui::slint::SessionState>()
        .set_invite_busy(state.invite_busy);
    window
        .global::<crate::ui::slint::SessionState>()
        .set_invite_error(SharedString::from(
            state.invite_error.as_deref().unwrap_or_default(),
        ));
    {
        use crate::ui::state::TrustPromptKind;
        let (kind, address, received, expected) = match &state.trust_prompt {
            None => (0, "", "", ""),
            Some(prompt) => (
                match prompt.kind {
                    TrustPromptKind::FirstUse => 1,
                    TrustPromptKind::FingerprintChanged => 2,
                    TrustPromptKind::IdentityChanged => 3,
                },
                prompt.address.as_str(),
                prompt.received.as_str(),
                prompt.expected.as_str(),
            ),
        };
        window
            .global::<crate::ui::slint::SessionState>()
            .set_trust_kind(kind);
        window
            .global::<crate::ui::slint::SessionState>()
            .set_trust_address(SharedString::from(address));
        window
            .global::<crate::ui::slint::SessionState>()
            .set_trust_received(SharedString::from(
                vnox_client::net::trust::display_fingerprint(received),
            ));
        window
            .global::<crate::ui::slint::SessionState>()
            .set_trust_expected(SharedString::from(
                vnox_client::net::trust::display_fingerprint(expected),
            ));
    }
    if let ConnState::Connected { ref node_name, .. } = state.conn {
        window
            .global::<crate::ui::slint::SessionState>()
            .set_node_initials(crate::ui::app::bridge::model::initials(node_name));
        window
            .global::<crate::ui::slint::SessionState>()
            .set_node_name(SharedString::from(node_name.as_str()));
    } else if matches!(state.conn, ConnState::Disconnected) {
        window
            .global::<crate::ui::slint::SessionState>()
            .set_node_name(SharedString::from(""));
    }
}
