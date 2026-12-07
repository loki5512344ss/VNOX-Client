use super::{AppState, ComponentHandle, MainWindow, NetCommand, Rc, RefCell, ui};

pub(in crate::app::bindings) fn history(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    let state = state.clone();
    window
        .global::<crate::ui::slint::ChatState>()
        .on_load_more(move |_| {
            state.borrow_mut().ui.status_msg =
                Some("Earlier history is not available with this protocol version.".into());
        });
}

pub(in crate::app::bindings) fn actions(window: &MainWindow, state: &Rc<RefCell<AppState>>) {
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_cancel_edit(move || {
                let mut s = state.borrow_mut();
                if s.ui.editing_message_id.take().is_some() {
                    s.ui.remember_draft(String::new());
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_react(move |msg_id, emoji| {
                let s = state.borrow();
                let command = ui::chat::events::reaction_command(
                    &s.ui,
                    &s.identity.pubkey_hex,
                    s.ui.active_channel.clone().unwrap_or_default(),
                    msg_id.to_string(),
                    emoji.to_string(),
                );
                let net = s.net.clone();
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
                ui::home::model::prepare_reply(&mut state.borrow_mut().ui, msg_id.as_str());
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
                let mut s = state.borrow_mut();
                if let Some(ch_id) = s.ui.active_channel.clone()
                    && let Some(msgs) = s.ui.messages.get(&ch_id)
                    && let Some(m) = msgs.iter().find(|m| m.message_id == msg_id.as_str())
                {
                    let content = m.content.clone();
                    s.ui.remember_draft(content);
                    s.ui.editing_message_id = Some(msg_id.to_string());
                }
            });
    }
    {
        let state = state.clone();
        window
            .global::<crate::ui::slint::ChatState>()
            .on_delete_msg(move |msg_id| {
                let s = state.borrow();
                let ch_id = s.ui.active_channel.clone().unwrap_or_default();
                let net = s.net.clone();
                drop(s);
                tokio::spawn(async move {
                    net.send(NetCommand::MessageDelete {
                        channel_id: ch_id,
                        message_id: msg_id.to_string(),
                    })
                    .await;
                });
            });
    }
}
