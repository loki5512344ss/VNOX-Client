use super::{
    MEDIA,
    model::{
        Animation, CANNOT_PASTE, DELIVERY_UNCONFIRMED, Entry, IMAGE_QUEUE_FULL, IMAGE_READY,
        IMAGE_TIMED_OUT, IMAGE_UNAVAILABLE, LOADING_IMAGE, PREVIEW_CACHE_FULL, Pending, Ready,
        show_status,
    },
};
use crate::ui::{
    chat::media::images as chat_images,
    i18n::{self, Message},
    slint::MainWindow,
};
use slint::{ComponentHandle, Model};
use std::time::Instant;
use vnox_client::proto::types::NetCommand;
pub fn tick(window: &MainWindow, state: &crate::AppState) {
    MEDIA.with(|m| {
        let mut m = m.borrow_mut();
        if m.generation != state.connection_generation {
            m.cache.clear();
            m.pending = None;
            m.clipboard_key = None;
            m.generation = state.connection_generation;
            window
                .global::<crate::ui::slint::ChatState>()
                .set_has_pending_image(false);
            window
                .global::<crate::ui::slint::ChatState>()
                .set_image_uploading(false);
            show_status(window, Message::Raw(String::new()));
        }
        let visible_model = if window
            .global::<crate::ui::slint::NavState>()
            .get_show_forum()
        {
            window
                .global::<crate::ui::slint::ChatState>()
                .get_forum_replies()
        } else {
            window
                .global::<crate::ui::slint::ChatState>()
                .get_messages()
        };
        let visible: Vec<String> = visible_model
            .iter()
            .filter_map(|item| source_key(&item.media_source, state))
            .collect();
        m.cache.retain(|key, _| visible.contains(key));
        while let Ok(ready) = m.rx.try_recv() {
            if ready.key == "upload-status" {
                window
                    .global::<crate::ui::slint::ChatState>()
                    .set_image_uploading(false);
                show_status(
                    window,
                    ready.result.err().unwrap_or(Message::Raw(String::new())),
                );
                window
                    .global::<crate::ui::slint::ChatState>()
                    .set_has_pending_image(m.pending.is_some());
                continue;
            }
            m.workers = m.workers.saturating_sub(1);
            if let Some(bytes) = ready.clipboard {
                let expected = format!(
                    "clipboard:{}:{}",
                    state.connection_generation,
                    state.ui.active_channel.as_deref().unwrap_or("")
                );
                if m.clipboard_key.as_deref() != Some(&ready.key)
                    || !ready.key.starts_with(&format!("{expected}:"))
                    || state.ui.active_dm_id.is_some()
                {
                    continue;
                }
                m.clipboard_key = None;
                match ready.result {
                    Ok(image) => {
                        let image = Animation::new(image);
                        window
                            .global::<crate::ui::slint::ChatState>()
                            .set_pending_image(image.frame());
                        window
                            .global::<crate::ui::slint::ChatState>()
                            .set_has_pending_image(true);
                        show_status(window, Message::from(IMAGE_READY));
                        m.pending = Some(Pending {
                            bytes,
                            image,
                            channel: state.ui.active_channel.clone().unwrap_or_default(),
                            generation: state.connection_generation,
                            request: None,
                            started: Instant::now(),
                        });
                    }
                    Err(e) => show_status(
                        window,
                        Message::with(CANNOT_PASTE, vec![("error", e.to_string())]),
                    ),
                }
                continue;
            }
            if !m.cache.contains_key(&ready.key) {
                continue;
            }
            match ready.result {
                Ok(image) => {
                    let image = Animation::new(image);
                    let total: usize = m
                        .cache
                        .values()
                        .filter_map(|e| e.image.as_ref())
                        .map(|a| a.bytes)
                        .sum();
                    if total + image.bytes > 64 * 1024 * 1024 {
                        m.cache.insert(ready.key, Entry::new(PREVIEW_CACHE_FULL));
                        continue;
                    }
                    m.cache.insert(
                        ready.key,
                        Entry {
                            image: Some(image),
                            error: Message::Raw(String::new()),
                            cause: None,
                            started: Instant::now(),
                        },
                    );
                }
                Err(e) => {
                    m.cache.insert(
                        ready.key,
                        Entry {
                            cause: Some(e),
                            ..Entry::new(IMAGE_UNAVAILABLE)
                        },
                    );
                }
            }
        }
        if let Some(p) = m.pending.as_mut() {
            if p.request.is_some() && p.started.elapsed().as_secs() > 35 {
                p.request = None;
                window
                    .global::<crate::ui::slint::ChatState>()
                    .set_image_uploading(false);
                show_status(window, Message::from(DELIVERY_UNCONFIRMED));
            }
            window
                .global::<crate::ui::slint::ChatState>()
                .set_pending_image(p.image.frame());
        }
        for entry in m.cache.values_mut() {
            if entry.image.is_none() && entry.loading() && entry.started.elapsed().as_secs() > 35 {
                entry.error = Message::from(IMAGE_TIMED_OUT);
            }
        }
        let pending_fetches = m
            .cache
            .iter()
            .filter(|(k, e)| k.starts_with("attachment:") && e.image.is_none() && e.loading())
            .count();
        let model = if window
            .global::<crate::ui::slint::NavState>()
            .get_show_forum()
        {
            window
                .global::<crate::ui::slint::ChatState>()
                .get_forum_replies()
        } else {
            window
                .global::<crate::ui::slint::ChatState>()
                .get_messages()
        };
        let mut slots = 3usize.saturating_sub(m.workers + pending_fetches);
        for row in 0..model.row_count() {
            let Some(mut item) = model.row_data(row) else {
                continue;
            };
            let previous = item.clone();
            let body = item.media_source.to_string();
            let source = body.as_str();
            let attachment = if window
                .global::<crate::ui::slint::NavState>()
                .get_show_forum()
            {
                None
            } else {
                source
                    .strip_prefix("vnox-attachment:")
                    .filter(|id| uuid::Uuid::parse_str(id).is_ok())
            };
            let remote = chat_images::image_url(source);
            let key = if let Some(id) = attachment {
                format!(
                    "attachment:{}:{}:{}",
                    state.connection_generation,
                    state.ui.active_channel.as_deref().unwrap_or(""),
                    id
                )
            } else if let Some(url) = &remote {
                format!("url:{url}")
            } else {
                continue;
            };
            if !m.cache.contains_key(&key) && slots > 0 && m.cache.len() < 24 {
                slots -= 1;
                m.cache.insert(key.clone(), Entry::new(LOADING_IMAGE));
                if let Some(attachment_id) = attachment {
                    let net = state.net.clone();
                    let channel_id = state.ui.active_channel.clone().unwrap_or_default();
                    let attachment_id = attachment_id.to_string();
                    let request_id = key.clone();
                    tokio::spawn(async move {
                        net.send(NetCommand::AttachmentFetch {
                            request_id,
                            channel_id,
                            attachment_id,
                        })
                        .await;
                    });
                } else if let Some(url) = remote {
                    m.workers += 1;
                    let tx = m.tx.clone();
                    let request = key.clone();
                    tokio::spawn(async move {
                        let result = async {
                            let bytes = chat_images::fetch(&url).await?;
                            tokio::task::spawn_blocking(move || chat_images::decode(&bytes)).await?
                        }
                        .await
                        .map_err(|e: anyhow::Error| chat_images::describe(&e));
                        let _ = tx.send(Ready {
                            key: request,
                            result,
                            clipboard: None,
                        });
                    });
                }
            }
            item.media_ready = false;
            item.media_animated = false;
            item.media_image = Default::default();
            item.media_status = i18n::text(IMAGE_QUEUE_FULL).into();
            if let Some(entry) = m.cache.get(&key) {
                if let Some(image) = &entry.image {
                    item.media_image = image.frame();
                    item.media_animated = image.frames.len() > 1;
                    item.media_ready = true;
                    item.media_ratio = image.ratio;
                    item.media_status = "".into();
                } else {
                    item.media_status = entry.status().into();
                }
            }
            if attachment.is_some() {
                item.content = "".into();
            }
            if item.media_ready != previous.media_ready
                || item.media_animated != previous.media_animated
                || item.media_image != previous.media_image
                || item.media_status != previous.media_status
                || item.media_ratio != previous.media_ratio
                || item.content != previous.content
            {
                model.set_row_data(row, item);
            }
        }
    });
}

fn source_key(source: &str, state: &crate::AppState) -> Option<String> {
    if crate::ui::forum::visible(&state.ui) && source.starts_with("vnox-attachment:") {
        return None;
    }
    if let Some(id) = source
        .strip_prefix("vnox-attachment:")
        .filter(|id| uuid::Uuid::parse_str(id).is_ok())
    {
        Some(format!(
            "attachment:{}:{}:{}",
            state.connection_generation,
            state.ui.active_channel.as_deref().unwrap_or(""),
            id
        ))
    } else {
        chat_images::image_url(source).map(|url| format!("url:{url}"))
    }
}
