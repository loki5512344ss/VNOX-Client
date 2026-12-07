use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use crate::ui::state::ConnState;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;
mod actions;
pub(super) use actions::{actions, history};

pub(super) fn send(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_retry_all_dm(move || {
                let mut state = state.borrow_mut();
                let mut pending: Vec<_> = state
                    .ui
                    .olm_outbox
                    .iter()
                    .filter(|(_, item)| {
                        Some(&item.conversation_id) == state.ui.active_dm_id.as_ref()
                            && matches!(item.state, crate::ui::state::dm::DmDelivery::Failed(_))
                    })
                    .map(|(id, item)| (id.clone(), item.clone()))
                    .collect();
                pending.sort_by_key(|(_, item)| item.timestamp);
                let mut commands = Vec::new();
                for (id, item) in pending {
                    match ui::home::olm::queue_olm_send(&mut state.ui, &id, &item.content) {
                        Ok(command) => commands.push(command),
                        Err(error) => {
                            state.ui.dm_error = Some(error.into());
                            break;
                        }
                    }
                }
                let net = state.net.clone();
                tokio::spawn(async move {
                    for command in commands {
                        net.send(command).await;
                    }
                });
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_discard_all_dm(move || {
                let mut state = state.borrow_mut();
                let ids: Vec<_> = state
                    .ui
                    .olm_outbox
                    .iter()
                    .filter(|(_, item)| {
                        Some(&item.conversation_id) == state.ui.active_dm_id.as_ref()
                            && matches!(item.state, crate::ui::state::dm::DmDelivery::Failed(_))
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                for id in ids {
                    if let Err(error) = ui::home::send::discard_failed(&mut state.ui, &id) {
                        state.ui.dm_error = Some(error.into());
                        break;
                    }
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_discard_dm(move |id| {
                let mut state = state.borrow_mut();
                if let Err(error) = ui::home::send::discard_failed(&mut state.ui, id.as_str()) {
                    state.ui.dm_error = Some(error.into());
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_retry_dm(move |id| {
                let mut state = state.borrow_mut();
                let Some(pending) = state.ui.olm_outbox.get(id.as_str()).cloned() else {
                    return;
                };
                if state.ui.active_dm_id.as_deref() != Some(&pending.conversation_id) {
                    return;
                }
                match ui::home::olm::queue_olm_send(&mut state.ui, id.as_str(), &pending.content) {
                    Ok(command) => {
                        let net = state.net.clone();
                        tokio::spawn(async move {
                            net.send(command).await;
                        });
                    }
                    Err(error) => state.ui.dm_error = Some(error.into()),
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_trust_dm_key(move |reviewed| {
                let state = state.borrow();
                let Some(account) = state
                    .ui
                    .active_dm_id
                    .as_deref()
                    .and_then(|id| id.strip_prefix("olm:"))
                else {
                    return;
                };
                let Some((expected, replacement)) = state
                    .ui
                    .olm_key_changes
                    .values()
                    .filter(|(_, device)| device.account_id == account)
                    .min_by(|a, b| a.1.device_id.cmp(&b.1.device_id))
                else {
                    return;
                };
                if ui::home::send::trust_token(&(expected.clone(), replacement.clone()))
                    != reviewed.as_str()
                {
                    return;
                }
                if let ConnState::Connected { session_id, .. } = &state.ui.conn {
                    let command = NetCommand::ForSession {
                        session_id: session_id.clone(),
                        command: Box::new(NetCommand::OlmTrustDevice {
                            expected: expected.clone(),
                            replacement: replacement.clone(),
                        }),
                    };
                    let net = state.net.clone();
                    tokio::spawn(async move {
                        net.send(command).await;
                    });
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_send_message(move |ch_id, text| {
                let ch_id = ch_id.to_string();
                let text = text.to_string();
                if text.trim().is_empty() {
                    return;
                }
                let mut s = state.borrow_mut();
                if !matches!(s.ui.conn, ConnState::Connected { .. }) {
                    s.ui.status_msg =
                        Some("Not connected to a server. Your draft has been kept.".into());
                    return;
                }
                if s.ui.active_dm_id.is_none()
                    && !s
                        .ui
                        .channels
                        .iter()
                        .any(|channel| channel.id == ch_id && channel.kind == "text")
                {
                    return;
                }
                if s.ui.active_dm_id.is_some() {
                    let id = uuid::Uuid::new_v4().to_string();
                    s.ui.remember_draft(text.clone());
                    let plaintext = if s.ui.replying_to_message.is_some() {
                        ui::chat::behavior::quoted_dm_text(
                            &s.ui.replying_to_sender,
                            &s.ui.replying_to_content,
                            &text,
                        )
                    } else {
                        text.clone()
                    };
                    match ui::home::olm::queue_olm_send(&mut s.ui, &id, &plaintext) {
                        Ok(command) => {
                            s.ui.replying_to_message = None;
                            s.ui.replying_to_sender.clear();
                            s.ui.replying_to_content.clear();
                            let net = s.net.clone();
                            drop(s);
                            tokio::spawn(async move {
                                net.send(command).await;
                            });
                        }
                        Err(message) => s.ui.dm_error = Some(message.into()),
                    }
                    return;
                }

                if let Some(edit_id) = s.ui.editing_message_id.take() {
                    let net = s.net.clone();
                    s.ui.remember_draft(String::new());
                    drop(s);
                    tokio::spawn(async move {
                        net.send(NetCommand::MessageEdit {
                            channel_id: ch_id,
                            message_id: edit_id,
                            content: text,
                        })
                        .await;
                    });
                    return;
                }

                let reply_to = s.ui.replying_to_message.take();
                s.ui.replying_to_sender.clear();
                s.ui.replying_to_content.clear();
                s.ui.remember_draft(String::new());
                let net = s.net.clone();
                drop(s);

                if !ch_id.is_empty() {
                    tokio::spawn(async move {
                        net.send(NetCommand::SendChat {
                            channel_id: ch_id,
                            content: text,
                            reply_to,
                        })
                        .await;
                    });
                }
            });
    }
}
