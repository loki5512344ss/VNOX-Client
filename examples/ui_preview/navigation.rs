//! Local UI interactions only; callbacks never invoke application services.
use crate::{MainWindow, cli::Screen, fixtures, model};
use slint::{ComponentHandle, Model};
#[path = "bindings/messages.rs"]
mod message_bindings;

pub fn show(window: &MainWindow, screen: Screen) {
    if screen == Screen::Connect {
        window
            .global::<crate::generated::SessionState>()
            .set_node_name("".into());
    } else if window
        .global::<crate::generated::SessionState>()
        .get_node_name()
        .is_empty()
    {
        window
            .global::<crate::generated::SessionState>()
            .set_node_name("VNOX Community".into());
    }
    window
        .global::<crate::generated::NavState>()
        .set_show_chat(matches!(
            screen,
            Screen::Chat | Screen::Dm | Screen::Settings
        ));
    window
        .global::<crate::generated::NavState>()
        .set_show_friends(screen == Screen::Home);
    window
        .global::<crate::generated::NavState>()
        .set_show_dms(matches!(screen, Screen::Home | Screen::Dm));
    window
        .global::<crate::generated::NavState>()
        .set_show_voice(screen == Screen::Voice);
    window
        .global::<crate::generated::NavState>()
        .set_show_forum(screen == Screen::Forum);
    window
        .global::<crate::generated::SettingsState>()
        .set_settings_open(screen == Screen::Settings);
    window
        .global::<crate::generated::ChatState>()
        .set_is_dm(screen == Screen::Dm);
    window
        .global::<crate::generated::ChatState>()
        .set_e2ee_enabled(screen == Screen::Dm);
    window
        .global::<crate::generated::ChatState>()
        .set_dm_partner_name("Maya Chen".into());
    window
        .global::<crate::generated::HomeState>()
        .set_active_dm_id("person-1".into());
    window
        .global::<crate::generated::VoiceState>()
        .set_voice_connected(screen == Screen::Voice);
    let channel_name = match screen {
        Screen::Voice => Some(
            window
                .global::<crate::generated::VoiceState>()
                .get_voice_channel_name(),
        ),
        Screen::Forum => Some(
            window
                .global::<crate::generated::ChatState>()
                .get_forum_channel_name(),
        ),
        Screen::Chat => Some("general".into()),
        _ => None,
    };
    if let Some(channel) = channel_name.and_then(|name| {
        fixtures::channels()
            .into_iter()
            .find(|channel| channel.name == name)
    }) {
        window
            .global::<crate::generated::NavState>()
            .set_active_channel_id(channel.channel_id);
        window
            .global::<crate::generated::NavState>()
            .set_active_channel_name(channel.name);
    }
}

pub fn bind(window: &MainWindow) {
    message_bindings::bind(window);
    let weak = window.as_weak();
    window
        .global::<crate::generated::SessionState>()
        .on_connect(move |_| {
            if let Some(w) = weak.upgrade() {
                show(&w, Screen::Chat);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::SessionState>()
        .on_disconnect(move || {
            if let Some(w) = weak.upgrade() {
                show(&w, Screen::Connect);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::NavState>()
        .on_show_friends_view(move || {
            if let Some(w) = weak.upgrade() {
                show(&w, Screen::Home);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::HomeState>()
        .on_friends_tab_changed(move |tab| {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::HomeState>()
                    .set_friends_active_tab(tab);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::NavState>()
        .on_show_voice_view(move || {
            if let Some(w) = weak.upgrade() {
                show(&w, Screen::Voice);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::SettingsState>()
        .on_open_settings(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::SettingsState>()
                    .set_settings_open(true);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::SettingsState>()
        .on_close_settings(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::SettingsState>()
                    .set_settings_open(false);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::NavState>()
        .on_channel_selected(move |id| {
            let Some(w) = weak.upgrade() else { return };
            if let Some(channel) = fixtures::channels()
                .into_iter()
                .find(|ch| ch.channel_id == id)
            {
                let screen = match channel.kind.as_str() {
                    "voice" => Screen::Voice,
                    "forum" => Screen::Forum,
                    _ => Screen::Chat,
                };
                show(&w, screen);
                w.global::<crate::generated::NavState>()
                    .set_active_channel_id(id);
                w.global::<crate::generated::NavState>()
                    .set_active_channel_name(channel.name.clone());
                if screen == Screen::Voice {
                    w.global::<crate::generated::VoiceState>()
                        .set_voice_channel_name(channel.name);
                }
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::NavState>()
        .on_guild_selected(move |index| {
            let Some(w) = weak.upgrade() else { return };
            let guilds = fixtures::guilds(index);
            let Some(guild) = usize::try_from(index).ok().and_then(|i| guilds.get(i)) else {
                return;
            };
            show(&w, Screen::Chat);
            w.global::<crate::generated::SessionState>()
                .set_node_name(guild.name.clone());
            w.global::<crate::generated::NavState>()
                .set_active_guild_idx(index);
            w.global::<crate::generated::NavState>()
                .set_guilds(model(guilds));
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::HomeState>()
        .on_dm_selected(move |id| {
            let Some(w) = weak.upgrade() else { return };
            if let Some(dm) = fixtures::dms().into_iter().find(|dm| dm.dm_id == id) {
                show(&w, Screen::Dm);
                w.global::<crate::generated::HomeState>()
                    .set_active_dm_id(id);
                w.global::<crate::generated::ChatState>()
                    .set_dm_partner_name(dm.name);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::HomeState>()
        .on_start_dm(move |id| {
            let Some(w) = weak.upgrade() else { return };
            show(&w, Screen::Dm);
            w.global::<crate::generated::HomeState>()
                .set_active_dm_id(id.clone());
            if let Some(friend) = fixtures::friends().into_iter().find(|f| f.user_id == id) {
                w.global::<crate::generated::ChatState>()
                    .set_dm_partner_name(friend.nickname);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::VoiceState>()
        .on_toggle_mic(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::VoiceState>()
                    .set_mic_enabled(!w.global::<crate::generated::VoiceState>().get_mic_enabled());
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::VoiceState>()
        .on_toggle_deafen(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::VoiceState>()
                    .set_deafened(!w.global::<crate::generated::VoiceState>().get_deafened());
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::VoiceState>()
        .on_leave_voice(move || {
            if let Some(w) = weak.upgrade() {
                show(&w, Screen::Chat);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::ChatState>()
        .on_forum_open_topic(move |id| {
            let Some(w) = weak.upgrade() else { return };
            if let Some(topic) = fixtures::topics().into_iter().find(|t| t.id == id) {
                w.global::<crate::generated::ChatState>()
                    .set_forum_topic_title(topic.title);
                w.global::<crate::generated::ChatState>()
                    .set_forum_topic_open(true);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::ChatState>()
        .on_forum_back(move || {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::ChatState>()
                    .set_forum_topic_open(false);
            }
        });
    let weak = window.as_weak();
    window
        .global::<crate::generated::ChatState>()
        .on_send_message(move |_, text| {
            let Some(w) = weak.upgrade() else { return };
            if text.trim().is_empty() {
                return;
            }
            let messages = w.global::<crate::generated::ChatState>().get_messages();
            let Some(messages) = messages
                .as_any()
                .downcast_ref::<slint::VecModel<crate::MessageItem>>()
            else {
                return;
            };
            messages.push(crate::MessageItem {
                message_id: format!("preview-sent-{}", messages.row_count()).into(),
                sender_id: "person-0".into(),
                media_source: text.clone(),
                content: text,
                sender_name: "Alex Morgan".into(),
                avatar_text: "AM".into(),
                is_own: true,
                show_author: true,
                timestamp: "12:45".into(),
                ..Default::default()
            });
            w.global::<crate::generated::ChatState>()
                .set_input_text("".into());
        });
}
