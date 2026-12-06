use crate::AppState;
use crate::ui;
use crate::ui::slint::MainWindow;
use crate::ui::state::ConnState;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
use vnox_client::proto::types::NetCommand;

pub(super) fn send(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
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
                    match ui::home::olm::olm_send_command(&s.ui, &id, &text) {
                        Ok(command) => {
                            let active = s.ui.active_dm_id.clone();
                            if let Some(conversation) =
                                s.ui.dm_conversations.iter_mut().find(|conversation| {
                                    Some(&conversation.dm_id) == active.as_ref()
                                })
                            {
                                conversation.pending_message = Some((id, text));
                            }
                            let net = s.net.clone();
                            drop(s);
                            tokio::spawn(async move {
                                net.send(command).await;
                            });
                        }
                        Err(message) => s.ui.status_msg = Some(message.into()),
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

pub(super) fn history(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_load_more(move |_| {
                state.borrow_mut().ui.status_msg =
                    Some("Earlier history is not available with this protocol version.".into());
            });
    }
}

pub(super) fn actions(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_react(move |msg_id, emoji| {
                let msg_id = msg_id.to_string();
                let emoji = emoji.to_string();
                let s = state.borrow();
                let ch_id = s.ui.active_channel.clone().unwrap_or_default();
                let net = s.net.clone();
                let command = ui::chat::events::reaction_command(
                    &s.ui,
                    &s.identity.pubkey_hex,
                    ch_id,
                    msg_id,
                    emoji,
                );
                drop(s);
                tokio::spawn(async move {
                    net.send(command).await;
                });
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_reply_to_msg(move |msg_id| {
                let msg_id = msg_id.to_string();
                let mut s = state.borrow_mut();
                s.ui.replying_to_message = Some(msg_id.clone());
                if let Some(ch_id) = s.ui.active_channel.clone()
                    && let Some(msgs) = s.ui.messages.get(&ch_id)
                    && let Some(m) = msgs.iter().find(|m| m.message_id == msg_id)
                {
                    let sender = m.sender_id.clone();
                    let content = m.content.clone();
                    s.ui.replying_to_sender = s.ui.nick_for(&sender).to_owned();
                    s.ui.replying_to_content = content;
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_cancel_reply(move || {
                let mut s = state.borrow_mut();
                s.ui.replying_to_message = None;
                s.ui.replying_to_sender.clear();
                s.ui.replying_to_content.clear();
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_edit_msg(move |msg_id| {
                let msg_id = msg_id.to_string();
                let mut s = state.borrow_mut();
                if let Some(ch_id) = s.ui.active_channel.clone()
                    && let Some(msgs) = s.ui.messages.get(&ch_id)
                    && let Some(m) = msgs.iter().find(|m| m.message_id == msg_id)
                {
                    let content = m.content.clone();
                    s.ui.remember_draft(content);
                    s.ui.editing_message_id = Some(msg_id);
                }
            });
    }

    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_delete_msg(move |msg_id| {
                let msg_id = msg_id.to_string();
                let s = state.borrow();
                let ch_id = s.ui.active_channel.clone().unwrap_or_default();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::MessageDelete {
                        channel_id: ch_id,
                        message_id: msg_id,
                    })
                    .await;
                });
            });
    }
}
