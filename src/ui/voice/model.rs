use crate::ui::state::UiState;
use slint::{ComponentHandle, Model, SharedString, VecModel};
use std::rc::Rc;
type MainWindow = crate::ui::slint::MainWindow;
type VoiceMemberItem = crate::ui::slint::VoiceMemberItem;
use crate::ui::app::bridge::model::{initials, profile_avatar};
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
            VoiceMemberItem {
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
