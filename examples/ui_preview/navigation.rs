//! Local UI interactions only; callbacks never invoke application services.
use crate::{MainWindow, cli::Screen, fixtures};
use slint::{ComponentHandle, Model};
#[path = "bindings/channels.rs"]
mod channels;
#[path = "bindings/messages.rs"]
mod message_bindings;
#[path = "voice/share.rs"]
mod share;
#[path = "bindings/switcher.rs"]
mod switcher;
use crate::generated as keyboard_types;
#[path = "../../src/ui/nav/keyboard/mod.rs"]
mod keyboard;
use crate::generated as emoji_types;
#[path = "../../src/ui/emoji/mod.rs"]
#[allow(
    dead_code,
    reason = "The preview reuses the production picker without its message glyph lookup callers."
)]
mod emoji;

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
    if let Some(person) = fixtures::friends()
        .into_iter()
        .find(|person| person.user_id == "person-1")
    {
        let chat = window.global::<crate::generated::ChatState>();
        chat.set_dm_partner_avatar(person.avatar);
        chat.set_dm_partner_has_avatar(person.has_avatar);
        chat.set_dm_partner_initials(person.avatar_text);
    }
    window
        .global::<crate::generated::HomeState>()
        .set_active_dm_id(if screen == Screen::Dm { "person-1" } else { "" }.into());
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
        Screen::Chat => Some({
            let name = window
                .global::<crate::generated::NavState>()
                .get_active_channel_name();
            if !fixtures::channels()
                .iter()
                .any(|channel| channel.name == name && channel.kind == "text")
            {
                "general".into()
            } else {
                name
            }
        }),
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
    keyboard::wire(window);
    emoji::wire(window);
    if let Some(dialog) = share::prepare(window, crate::generated::ScreenShareWindow::new()) {
        let weak = window.as_weak();
        window
            .global::<crate::generated::VoiceState>()
            .on_open_screen_share(move || {
                if let Some(main) = weak.upgrade() {
                    share::show(&main, &dialog);
                }
            });
    }
    message_bindings::bind(window);
    switcher::bind(window);
    channels::bind(window);
    let weak = window.as_weak();
    window
        .global::<crate::generated::SessionState>()
        .on_connect(move |_| {
            if let Some(w) = weak.upgrade() {
                w.global::<crate::generated::SessionState>()
                    .set_node_list_open(false);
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
        .global::<crate::generated::HomeState>()
        .on_dm_selected(move |id| {
            let Some(w) = weak.upgrade() else { return };
            if let Some(dm) = fixtures::dms().into_iter().find(|dm| dm.dm_id == id) {
                show(&w, Screen::Dm);
                w.global::<crate::generated::HomeState>()
                    .set_active_dm_id(id.clone());
                w.global::<crate::generated::ChatState>()
                    .set_dm_partner_name(dm.name);
                let chat = w.global::<crate::generated::ChatState>();
                chat.set_dm_partner_avatar(dm.avatar);
                chat.set_dm_partner_has_avatar(dm.has_avatar);
                chat.set_dm_partner_initials(dm.avatar_text);
                chat.set_dm_partner_id(id);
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
                let chat = w.global::<crate::generated::ChatState>();
                chat.set_dm_partner_avatar(friend.avatar);
                chat.set_dm_partner_has_avatar(friend.has_avatar);
                chat.set_dm_partner_initials(friend.avatar_text);
                chat.set_dm_partner_id(friend.user_id);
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
            let text = message_bindings::reply_plaintext(&w, text);
            w.global::<crate::generated::ChatState>()
                .set_replying_to_message("".into());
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
    switcher::memory::bind(window);
}
