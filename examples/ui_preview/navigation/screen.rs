use crate::{MainWindow, cli::Screen, fixtures};
use slint::ComponentHandle;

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
