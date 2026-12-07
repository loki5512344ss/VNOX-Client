use crate::ui::state::UiState;
use slint::{ComponentHandle, Model, SharedString, VecModel};
use std::rc::Rc;
type MainWindow = crate::ui::slint::MainWindow;
type VoiceMemberItem = crate::ui::slint::VoiceMemberItem;
use crate::ui::app::bridge::model::{initials, profile_avatar};
use crate::ui::tile_palette as palette;

struct AvatarColor {
    image: slint::Image,
    fallback: [u8; 3],
    color: [u8; 3],
}

thread_local! {
    // Avatar pixels are immutable. Speaking updates reuse a bounded palette cache.
    static COLORS: std::cell::RefCell<Vec<AvatarColor>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(in crate::ui) fn avatar_color(avatar: &slint::Image, fallback: [u8; 3]) -> [u8; 3] {
    if avatar.size().width == 0 {
        return fallback;
    }
    COLORS.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(entry) = cache
            .iter()
            .find(|entry| &entry.image == avatar && entry.fallback == fallback)
        {
            return entry.color;
        }
        let pixels = avatar
            .to_rgba8()
            .map(|buffer| {
                buffer
                    .as_slice()
                    .iter()
                    .map(|p| [p.r, p.g, p.b, p.a])
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let color = palette::dominant_color(&pixels, fallback);
        if cache.len() >= 128 {
            cache.remove(0);
        }
        cache.push(AvatarColor {
            image: avatar.clone(),
            fallback,
            color,
        });
        color
    })
}

fn color(rgb: [u8; 3]) -> slint::Color {
    slint::Color::from_rgb_u8(rgb[0], rgb[1], rgb[2])
}
#[cfg(test)]
#[path = "../../../tests/unit/ui/voice/palette_tests.rs"]
mod palette_tests;
pub(in crate::ui) fn sync_voice(window: &MainWindow, state: &UiState, own_user_id: &str) {
    let members: Vec<VoiceMemberItem> = state
        .channels
        .iter()
        .filter(|c| {
            matches!(
                &state.voice,
                crate::ui::state::VoiceUiState::Active { channel } if channel == &c.id
            )
        })
        .flat_map(|c| c.members.iter())
        .map(|device| {
            let user_id = device.clone();
            let nick = state.nick_for(device);
            let avatar = profile_avatar(state, device, own_user_id);
            let initials_color = palette::initials_color(nick);
            let seed = avatar_color(&avatar, initials_color);
            VoiceMemberItem {
                tile_dark: color(palette::tile_color(seed, false)),
                tile_light: color(palette::tile_color(seed, true)),
                initials_color: color(initials_color),
                has_avatar: avatar.size().width > 0,
                avatar,
                avatar_text: initials(nick),
                is_own: user_id == own_user_id,
                user_id: SharedString::from(user_id.clone()),
                nickname: SharedString::from(nick),
                speaking: if user_id == own_user_id {
                    state.local_speaking
                } else {
                    state.remote_speaking && state.last_remote_speaker_id == user_id
                },
            }
        })
        .collect();
    let current = window
        .global::<crate::ui::slint::VoiceState>()
        .get_voice_members();
    if current.row_count() != members.len()
        || !current.iter().zip(&members).all(|(a, b)| {
            a.user_id == b.user_id
                && a.nickname == b.nickname
                && a.speaking == b.speaking
                && a.avatar_text == b.avatar_text
                && a.is_own == b.is_own
                && a.tile_dark == b.tile_dark
                && a.tile_light == b.tile_light
                && a.initials_color == b.initials_color
                && a.has_avatar == b.has_avatar
                && (!a.has_avatar || a.avatar == b.avatar)
        })
    {
        window
            .global::<crate::ui::slint::VoiceState>()
            .set_voice_members(Rc::new(VecModel::from(members)).into());
    }
    window
        .global::<crate::ui::slint::VoiceState>()
        .set_mic_enabled(state.mic_enabled);
    window
        .global::<crate::ui::slint::VoiceState>()
        .set_deafened(state.deafen);

    if let crate::ui::state::VoiceUiState::Active { channel } = &state.voice {
        if let Some(ch) = state.channels.iter().find(|c| &c.id == channel) {
            window
                .global::<crate::ui::slint::VoiceState>()
                .set_voice_channel_name(SharedString::from(ch.name.as_str()));
        }
    } else {
        window
            .global::<crate::ui::slint::VoiceState>()
            .set_voice_channel_name("".into());
    }
    let status = state.voice_status();
    window
        .global::<crate::ui::slint::VoiceState>()
        .set_voice_connected(status == crate::ui::state::VoiceStatus::Connected);
    window
        .global::<crate::ui::slint::VoiceState>()
        .set_voice_joining(status == crate::ui::state::VoiceStatus::Joining);

    let banner = match (state.local_speaking, state.remote_speaking) {
        (true, true) => crate::ui::i18n::text("You and others are talking"),
        (true, false) => crate::ui::i18n::text("You are talking"),
        (false, true) => crate::ui::i18n::format(
            "{name} is talking",
            &[(
                "name",
                state.nick_for(&state.last_remote_speaker_id).to_string(),
            )],
        ),
        _ => String::new(),
    };
    window
        .global::<crate::ui::slint::VoiceState>()
        .set_activity_banner(SharedString::from(banner));
}
