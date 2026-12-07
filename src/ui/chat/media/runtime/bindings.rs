use super::{
    MEDIA,
    model::{
        ATTACHMENTS_IN_CHANNELS, PREPARING_IMAGE, Ready, SELECT_ORIGINAL_CHANNEL, SENDING_IMAGE,
        WAIT_FOR_OPERATION, show_status,
    },
};
use crate::ui::{chat::media::images as chat_images, i18n::Message, slint::MainWindow};
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc, time::Instant};
use vnox_client::proto::types::NetCommand;
pub fn wire(window: &MainWindow, state: &Rc<RefCell<crate::AppState>>) {
    let draft_state = state.clone();
    crate::ui::chat::models::wire(window, move || {
        draft_state.borrow().ui.chat_input.as_str().into()
    });
    let weak = window.as_weak();
    let paste_state = state.clone();
    window
        .global::<crate::ui::slint::ChatState>()
        .on_paste_image(move || {
            let Some(win) = weak.upgrade() else {
                return false;
            };
            let s = paste_state.borrow();
            // A failed image lookup must leave normal text paste to TextInput.
            let Ok(clipboard) = chat_images::clipboard_image() else {
                return false;
            };
            if MEDIA.with(|m| {
                let m = m.borrow();
                m.workers
                    + m.cache
                        .iter()
                        .filter(|(key, entry)| key.starts_with("attachment:") && entry.loading())
                        .count()
                    >= 3
                    || m.pending.as_ref().is_some_and(|p| p.request.is_some())
            }) {
                show_status(&win, Message::from(WAIT_FOR_OPERATION));
                return true;
            }
            if s.ui.active_dm_id.is_some() || s.ui.active_channel.is_none() {
                show_status(&win, Message::from(ATTACHMENTS_IN_CHANNELS));
                return true;
            }
            let channel = s.ui.active_channel.clone().unwrap_or_default();
            let generation = s.connection_generation;
            MEDIA.with(|m| {
                let mut m = m.borrow_mut();
                if m.pending.as_ref().is_some_and(|p| p.request.is_some()) {
                    return;
                }
                let tx = m.tx.clone();
                m.workers += 1;
                let clipboard_key =
                    format!("clipboard:{generation}:{channel}:{}", uuid::Uuid::new_v4());
                m.clipboard_key = Some(clipboard_key.clone());
                tokio::task::spawn_blocking(move || {
                    let result = chat_images::encode_clipboard_png(clipboard)
                        .and_then(|bytes| chat_images::decode(&bytes).map(|image| (bytes, image)));
                    match result {
                        Ok((bytes, image)) => {
                            let _ = tx.send(Ready {
                                key: clipboard_key,
                                result: Ok(image),
                                clipboard: Some(bytes),
                            });
                        }
                        Err(error) => {
                            let _ = tx.send(Ready {
                                key: clipboard_key,
                                result: Err(chat_images::describe(&error)),
                                clipboard: Some(Vec::new()),
                            });
                        }
                    }
                });
            });
            show_status(&win, Message::from(PREPARING_IMAGE));
            true
        });
    let weak = window.as_weak();
    window
        .global::<crate::ui::slint::ChatState>()
        .on_cancel_image(move || {
            let cancelled = MEDIA.with(|m| {
                let mut m = m.borrow_mut();
                if m.pending.as_ref().is_some_and(|p| p.request.is_some()) {
                    return false;
                }
                m.pending = None;
                m.clipboard_key = None;
                true
            });
            if !cancelled {
                return;
            }
            if let Some(w) = weak.upgrade() {
                w.global::<crate::ui::slint::ChatState>()
                    .set_has_pending_image(false);
                show_status(&w, Message::Raw(String::new()));
            }
        });
    let state = state.clone();
    let weak = window.as_weak();
    window
        .global::<crate::ui::slint::ChatState>()
        .on_send_image(move || {
            let s = state.borrow();
            let net = s.net.clone();
            MEDIA.with(|m| {
                let mut m = m.borrow_mut();
                let Some(p) = m.pending.as_mut() else { return };
                if p.request.is_some() {
                    return;
                }
                if p.generation != s.connection_generation
                    || s.ui.active_dm_id.is_some()
                    || s.ui.active_channel.as_deref() != Some(&p.channel)
                    || !matches!(s.ui.conn, crate::ui::state::ConnState::Connected { .. })
                {
                    if let Some(w) = weak.upgrade() {
                        show_status(&w, Message::from(SELECT_ORIGINAL_CHANNEL));
                    }
                    return;
                }
                let request_id = uuid::Uuid::new_v4().to_string();
                p.request = Some(request_id.clone());
                p.started = Instant::now();
                let channel_id = p.channel.clone();
                let data = p.bytes.clone();
                tokio::spawn(async move {
                    net.send(NetCommand::AttachmentUpload {
                        request_id,
                        channel_id,
                        data,
                    })
                    .await;
                });
                if let Some(w) = weak.upgrade() {
                    w.global::<crate::ui::slint::ChatState>()
                        .set_image_uploading(true);
                    show_status(&w, Message::from(SENDING_IMAGE));
                }
            });
        });
}
