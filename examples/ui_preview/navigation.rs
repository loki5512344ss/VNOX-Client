//! Local UI interactions only; callbacks never invoke application services.
use crate::{MainWindow, cli::Screen, fixtures, model};
use slint::{ComponentHandle, Model};

pub fn show(window: &MainWindow, screen: Screen) {
    if screen == Screen::Connect {
        window.set_node_name("".into());
    } else if window.get_node_name().is_empty() {
        window.set_node_name("VNOX Community".into());
    }
    window.set_show_chat(matches!(
        screen,
        Screen::Chat | Screen::Dm | Screen::Settings
    ));
    window.set_show_friends(screen == Screen::Home);
    window.set_show_dms(matches!(screen, Screen::Home | Screen::Dm));
    window.set_show_voice(screen == Screen::Voice);
    window.set_show_forum(screen == Screen::Forum);
    window.set_settings_open(screen == Screen::Settings);
    window.set_is_dm(screen == Screen::Dm);
    window.set_e2ee_enabled(screen == Screen::Dm);
    window.set_dm_partner_name("Maya Chen".into());
    window.set_active_dm_id("person-1".into());
    window.set_voice_connected(screen == Screen::Voice);
    let channel_name = match screen {
        Screen::Voice => Some(window.get_voice_channel_name()),
        Screen::Forum => Some(window.get_forum_channel_name()),
        Screen::Chat => Some("general".into()),
        _ => None,
    };
    if let Some(channel) = channel_name.and_then(|name| {
        fixtures::channels()
            .into_iter()
            .find(|channel| channel.name == name)
    }) {
        window.set_active_channel_id(channel.channel_id);
        window.set_active_channel_name(channel.name);
    }
}

pub fn bind(window: &MainWindow) {
    let weak = window.as_weak();
    window.on_connect(move |_| {
        if let Some(w) = weak.upgrade() {
            show(&w, Screen::Chat);
        }
    });
    let weak = window.as_weak();
    window.on_disconnect(move || {
        if let Some(w) = weak.upgrade() {
            show(&w, Screen::Connect);
        }
    });
    let weak = window.as_weak();
    window.on_show_friends_view(move || {
        if let Some(w) = weak.upgrade() {
            show(&w, Screen::Home);
        }
    });
    let weak = window.as_weak();
    window.on_friends_tab_changed(move |tab| {
        if let Some(w) = weak.upgrade() {
            w.set_friends_active_tab(tab);
        }
    });
    let weak = window.as_weak();
    window.on_show_voice_view(move || {
        if let Some(w) = weak.upgrade() {
            show(&w, Screen::Voice);
        }
    });
    let weak = window.as_weak();
    window.on_open_settings(move || {
        if let Some(w) = weak.upgrade() {
            w.set_settings_open(true);
        }
    });
    let weak = window.as_weak();
    window.on_close_settings(move || {
        if let Some(w) = weak.upgrade() {
            w.set_settings_open(false);
        }
    });
    let weak = window.as_weak();
    window.on_channel_selected(move |id| {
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
            w.set_active_channel_id(id);
            w.set_active_channel_name(channel.name.clone());
            if screen == Screen::Voice {
                w.set_voice_channel_name(channel.name);
            }
        }
    });
    let weak = window.as_weak();
    window.on_guild_selected(move |index| {
        let Some(w) = weak.upgrade() else { return };
        let guilds = fixtures::guilds(index);
        let Some(guild) = usize::try_from(index).ok().and_then(|i| guilds.get(i)) else {
            return;
        };
        show(&w, Screen::Chat);
        w.set_node_name(guild.name.clone());
        w.set_active_guild_idx(index);
        w.set_guilds(model(guilds));
    });
    let weak = window.as_weak();
    window.on_dm_selected(move |id| {
        let Some(w) = weak.upgrade() else { return };
        if let Some(dm) = fixtures::dms().into_iter().find(|dm| dm.dm_id == id) {
            show(&w, Screen::Dm);
            w.set_active_dm_id(id);
            w.set_dm_partner_name(dm.name);
        }
    });
    let weak = window.as_weak();
    window.on_start_dm(move |id| {
        let Some(w) = weak.upgrade() else { return };
        show(&w, Screen::Dm);
        w.set_active_dm_id(id.clone());
        if let Some(friend) = fixtures::friends().into_iter().find(|f| f.user_id == id) {
            w.set_dm_partner_name(friend.nickname);
        }
    });
    let weak = window.as_weak();
    window.on_toggle_mic(move || {
        if let Some(w) = weak.upgrade() {
            w.set_mic_enabled(!w.get_mic_enabled());
        }
    });
    let weak = window.as_weak();
    window.on_toggle_deafen(move || {
        if let Some(w) = weak.upgrade() {
            w.set_deafened(!w.get_deafened());
        }
    });
    let weak = window.as_weak();
    window.on_leave_voice(move || {
        if let Some(w) = weak.upgrade() {
            show(&w, Screen::Chat);
        }
    });
    let weak = window.as_weak();
    window.on_forum_open_topic(move |id| {
        let Some(w) = weak.upgrade() else { return };
        if let Some(topic) = fixtures::topics().into_iter().find(|t| t.id == id) {
            w.set_forum_topic_title(topic.title);
            w.set_forum_topic_open(true);
        }
    });
    let weak = window.as_weak();
    window.on_forum_back(move || {
        if let Some(w) = weak.upgrade() {
            w.set_forum_topic_open(false);
        }
    });
    let weak = window.as_weak();
    window.on_send_message(move |_, text| {
        let Some(w) = weak.upgrade() else { return };
        if text.trim().is_empty() {
            return;
        }
        let mut messages: Vec<_> = w.get_messages().iter().collect();
        messages.push(crate::MessageItem {
            content: text,
            sender_name: "Alex Morgan".into(),
            avatar_text: "AM".into(),
            is_own: true,
            show_author: true,
            timestamp: "12:45".into(),
            ..Default::default()
        });
        w.set_messages(model(messages));
        w.set_input_text("".into());
    });
}
