use std::rc::Rc;

use slint::{Model, ModelRc, SharedString, VecModel};

use crate::ui::state::{ConnState, UiState};

fn presence_label(status: &str) -> String {
    crate::ui::i18n::text(match status.to_ascii_lowercase().as_str() {
        "online" => "Online",
        "idle" | "away" => "Idle",
        "dnd" | "busy" => "Do not disturb",
        "pending" => "Pending",
        _ => "Offline",
    })
}

/// Presence dot variant for the avatar.
fn presence_key(status: &str) -> &'static str {
    match status.to_ascii_lowercase().as_str() {
        "online" => "online",
        "idle" | "away" => "idle",
        "dnd" | "busy" => "dnd",
        _ => "offline",
    }
}

type MainWindow = crate::ui::slint::MainWindow;
type BookmarkItem = crate::ui::slint::BookmarkItem;
type DmItem = crate::ui::slint::DmItem;
type GuildItem = crate::ui::slint::GuildItem;
type MessageItem = crate::ui::slint::MessageItem;
type MemberItem = crate::ui::slint::MemberItem;
type FriendItem = crate::ui::slint::FriendItem;
type VoiceMemberItem = crate::ui::slint::VoiceMemberItem;
type ReactionItem = crate::ui::slint::ReactionItem;

fn replace_model<T: Clone + PartialEq + 'static>(
    current: ModelRc<T>,
    items: Vec<T>,
    set: impl FnOnce(ModelRc<T>),
) {
    if !current.iter().eq(items.iter().cloned()) {
        set(Rc::new(VecModel::from(items)).into());
    }
}

pub(crate) fn initials(name: &str) -> SharedString {
    name.chars().take(2).collect::<String>().into()
}

/// Reaction chips of a message in a stable order, with the bundled emoji image when known.
fn reaction_items(m: &crate::ui::state::ChatMessage, own_user_id: &str) -> Vec<ReactionItem> {
    let mut reactions: Vec<(&String, &Vec<String>)> = m
        .reactions
        .iter()
        .filter(|(_, users)| !users.is_empty())
        .collect();
    reactions.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
    reactions
        .into_iter()
        .map(|(emoji, users)| {
            let image = crate::ui::emoji::image_for_glyph(emoji);
            ReactionItem {
                emoji: SharedString::from(emoji.as_str()),
                has_image: image.is_some(),
                image: image.unwrap_or_default(),
                count: users.len().min(i32::MAX as usize) as i32,
                mine: users.iter().any(|u| u == own_user_id),
            }
        })
        .collect()
}

/// Field by field comparison; `ModelRc` fields (reactions) compare by identity otherwise and
/// would make every refresh look like a change.
pub(crate) fn same_message(a: &MessageItem, b: &MessageItem) -> bool {
    a.message_id == b.message_id
        && a.sender_id == b.sender_id
        && a.sender_name == b.sender_name
        && a.content == b.content
        && a.media_source == b.media_source
        && a.timestamp == b.timestamp
        && a.is_own == b.is_own
        && a.edited == b.edited
        && a.reply_to == b.reply_to
        && a.has_avatar == b.has_avatar
        && (!a.has_avatar || a.avatar == b.avatar)
        && a.avatar_text == b.avatar_text
        && a.show_author == b.show_author
        && a.reactions.iter().eq(b.reactions.iter())
}

fn profile_avatar(state: &UiState, device: &str, own_device: &str) -> slint::Image {
    state
        .avatar_path_for(device, own_device)
        .as_deref()
        .map(super::avatar::central::image)
        .unwrap_or_default()
}

fn set_messages(
    window: &MainWindow,
    state: &UiState,
    msgs: &[crate::ui::state::ChatMessage],
    own_user_id: &str,
) {
    let now = chrono::Local::now();
    let items: Vec<MessageItem> = msgs
        .iter()
        .enumerate()
        .map(|(index, m)| MessageItem {
            media_image: Default::default(),
            media_ready: false,
            media_status: Default::default(),
            media_ratio: 1.0,
            avatar: profile_avatar(state, &m.sender_id, own_user_id),
            has_avatar: profile_avatar(state, &m.sender_id, own_user_id)
                .size()
                .width
                > 0,
            avatar_text: initials(state.nick_for(&m.sender_id)),
            show_author: index == 0
                || msgs[index - 1].sender_id != m.sender_id
                || !super::timestamps::same_day_at(
                    msgs[index - 1].timestamp,
                    m.timestamp,
                    &chrono::Local,
                )
                || m.timestamp.saturating_sub(msgs[index - 1].timestamp) > 300_000,
            message_id: SharedString::from(m.message_id.as_str()),
            sender_id: SharedString::from(m.sender_id.as_str()),
            sender_name: SharedString::from(state.nick_for(&m.sender_id)),
            media_source: m.content.as_str().into(),
            content: if m.content.starts_with("vnox-attachment:") {
                "".into()
            } else {
                m.content.as_str().into()
            },
            timestamp: SharedString::from(super::timestamps::format_at(m.timestamp, &now)),
            is_own: m.sender_id == own_user_id,
            edited: m.edited,
            reactions: Rc::new(VecModel::from(reaction_items(m, own_user_id))).into(),
            reply_to: SharedString::from(
                m.reply_to
                    .as_ref()
                    .map(|id| {
                        msgs.iter()
                            .find(|other| &other.message_id == id)
                            .map(|other| {
                                format!(
                                    "{}: {}",
                                    state.nick_for(&other.sender_id),
                                    other.content.chars().take(90).collect::<String>()
                                )
                            })
                            .unwrap_or_else(|| {
                                crate::ui::i18n::text("Original message unavailable")
                            })
                    })
                    .unwrap_or_default(),
            ),
        })
        .collect();
    let current = window.get_messages();
    if current.row_count() != items.len()
        || !current
            .iter()
            .zip(items.iter())
            .all(|(a, b)| same_message(&a, b))
    {
        window.set_messages(Rc::new(VecModel::from(items)).into());
    }
}

fn same_member(a: &MemberItem, b: &MemberItem) -> bool {
    a.user_id == b.user_id
        && a.nickname == b.nickname
        && a.status == b.status
        && a.presence == b.presence
        && a.avatar_text == b.avatar_text
        && a.is_own == b.is_own
        && a.has_avatar == b.has_avatar
        && (!a.has_avatar || a.avatar == b.avatar)
}

fn set_members_state(window: &MainWindow, state: &UiState, ch_id: &str, own_user_id: &str) {
    if let Some(ch) = state.channels.iter().find(|c| c.id == ch_id) {
        let items: Vec<MemberItem> = state
            .account_members(&ch.members)
            .into_iter()
            .map(|device| {
                let user_id = device.clone();
                let nick = state.nick_for(device);
                let is_own = user_id == own_user_id
                    || state
                        .member_profiles
                        .get(&user_id)
                        .zip(state.member_profiles.get(own_user_id))
                        .is_some_and(|(member, own)| !member.0.is_empty() && member.0 == own.0);
                // This client is connected whenever the member list is shown, so the local user
                // is online even though the server sends no presence update about oneself.
                let status = if is_own {
                    "online"
                } else {
                    state
                        .presences
                        .get(&user_id)
                        .map(|p| p.status.as_str())
                        .unwrap_or("online")
                };
                let avatar = profile_avatar(
                    state,
                    if is_own { own_user_id } else { device },
                    own_user_id,
                );
                MemberItem {
                    has_avatar: avatar.size().width > 0,
                    avatar,
                    avatar_text: initials(nick),
                    user_id: SharedString::from(user_id),
                    nickname: SharedString::from(nick),
                    status: presence_label(status).into(),
                    presence: presence_key(status).into(),
                    is_own,
                }
            })
            .collect();
        let current = window.get_members();
        if current.row_count() != items.len()
            || !current.iter().zip(&items).all(|(a, b)| same_member(&a, b))
        {
            window.set_members(Rc::new(VecModel::from(items)).into());
        }
    }
}

fn sync_sidebar(window: &MainWindow, state: &UiState, own_nickname: &str) {
    crate::ui::channel_admin::sync(window, state);
    let guild_id = state.active_guild_id.as_deref();
    let channels = crate::ui::channel_admin::sidebar_channels(state);
    replace_model(window.get_channels(), channels, |model| {
        window.set_channels(model)
    });

    let guilds: Vec<GuildItem> = state
        .guilds
        .iter()
        .map(|g| {
            let short: String = g.name.chars().take(2).collect();
            GuildItem {
                guild_id: SharedString::from(g.guild_id.as_str()),
                name: SharedString::from(g.name.as_str()),
                short_name: SharedString::from(short),
                selected: Some(g.guild_id.as_str()) == guild_id,
            }
        })
        .collect();
    replace_model(window.get_guilds(), guilds, |model| {
        window.set_guilds(model)
    });

    let dms: Vec<DmItem> = state
        .dm_conversations
        .iter()
        .map(|c| DmItem {
            dm_id: c.dm_id.as_str().into(),
            name: c.other_nickname.as_str().into(),
            unread: c.unread_count.min(i32::MAX as u32) as i32,
        })
        .collect();
    replace_model(window.get_dm_conversations(), dms, |model| {
        window.set_dm_conversations(model)
    });

    window.set_username(SharedString::from(own_nickname));
    window.set_own_initials(initials(own_nickname));
    window.set_user_status(crate::ui::i18n::text("Online").into());
    window.set_show_dms(state.browsing_dms);
    window.set_active_dm_id(state.active_dm_id.as_deref().unwrap_or("").into());
    window.set_replying_to_message(SharedString::from(
        state.replying_to_message.as_deref().unwrap_or(""),
    ));
    window.set_replying_to_sender(SharedString::from(state.replying_to_sender.as_str()));
    window.set_replying_to_content(SharedString::from(state.replying_to_content.as_str()));
    window.set_active_channel_id(SharedString::from(
        state.active_channel.as_deref().unwrap_or(""),
    ));
    window.set_active_guild_idx(state.active_guild_id.clone().map_or(-1, |id| {
        state
            .guilds
            .iter()
            .position(|g| g.guild_id == id)
            .map_or(-1, |i| i as i32)
    }));
}

fn sync_chat(window: &MainWindow, state: &UiState, own_user_id: &str) {
    let dm = state
        .active_dm_id
        .as_ref()
        .and_then(|id| state.dm_conversations.iter().find(|c| &c.dm_id == id));
    let channel = state
        .active_channel
        .as_ref()
        .and_then(|id| state.channels.iter().find(|c| &c.id == id));
    window.set_is_dm(dm.is_some());
    // Encryption is not advertised until the transport has a verified nonce/message-ID contract.
    window.set_e2ee_enabled(false);
    window.set_dm_partner_name(dm.map_or("", |c| c.other_nickname.as_str()).into());
    window.set_show_voice(state.showing_voice);
    window.set_show_chat(
        !state.showing_voice
            && (dm.is_some() || channel.is_some_and(|channel| channel.kind == "text")),
    );
    window.set_show_friends(!state.showing_voice && dm.is_none() && channel.is_none());
    if let Some(dm) = dm {
        window.set_active_channel_name(dm.other_nickname.as_str().into());
        set_messages(
            window,
            state,
            state
                .dm_messages
                .get(&dm.dm_id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            own_user_id,
        );
        replace_model(window.get_members(), Vec::<MemberItem>::new(), |m| {
            window.set_members(m)
        });
    } else if let Some(channel) = channel {
        window.set_active_channel_name(channel.name.as_str().into());
        set_messages(
            window,
            state,
            state
                .messages
                .get(&channel.id)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            own_user_id,
        );
        set_members_state(window, state, &channel.id, own_user_id);
    }
    // User edits are immediately written back through input-edited. Only a real
    // state change (navigation/send/edit) should replace the editor contents.
    if window.get_input_text().as_str() != state.chat_input {
        window.set_input_text(state.chat_input.as_str().into());
    }
}

fn sync_friends(window: &MainWindow, state: &UiState) {
    let friends: Vec<FriendItem> = state
        .friends
        .iter()
        .map(|f| FriendItem {
            user_id: SharedString::from(f.user_id.as_str()),
            nickname: SharedString::from(f.nickname.as_str()),
            avatar_text: initials(&f.nickname),
            status_label: presence_label(
                state
                    .presences
                    .get(&f.user_id)
                    .map(|p| p.status.as_str())
                    .unwrap_or("online"),
            )
            .into(),
            status: SharedString::from(
                state
                    .presences
                    .get(&f.user_id)
                    .map(|p| p.status.as_str())
                    .unwrap_or("online"),
            ),
        })
        .collect();
    let online_count = friends.iter().filter(|f| f.status != "offline").count();
    window.set_friends_online_count(i32::try_from(online_count).unwrap_or(i32::MAX));
    replace_model(window.get_friends(), friends, |model| {
        window.set_friends(model)
    });

    let pending: Vec<FriendItem> = state
        .pending_friend_requests
        .iter()
        .map(|f| FriendItem {
            user_id: SharedString::from(f.user_id.as_str()),
            nickname: SharedString::from(f.nickname.as_str()),
            avatar_text: initials(&f.nickname),
            status: "pending".into(),
            status_label: presence_label("pending").into(),
        })
        .collect();
    replace_model(window.get_pending_requests(), pending, |model| {
        window.set_pending_requests(model)
    });

    let blocked: Vec<SharedString> = state
        .blocked_users
        .iter()
        .map(|u| SharedString::from(u.as_str()))
        .collect();
    replace_model(window.get_blocked_users(), blocked, |model| {
        window.set_blocked_users(model)
    });

    window.set_friends_active_tab(SharedString::from(state.friends_tab.as_str()));
}

pub fn sync_voice(window: &MainWindow, state: &UiState, own_user_id: &str) {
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
    let current = window.get_voice_members();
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
        window.set_voice_members(Rc::new(VecModel::from(members)).into());
    }
    window.set_mic_enabled(state.mic_enabled);
    window.set_deafened(state.deafen);

    if let crate::ui::state::VoiceUiState::Active { channel } = &state.voice {
        if let Some(ch) = state.channels.iter().find(|c| &c.id == channel) {
            window.set_voice_channel_name(SharedString::from(ch.name.as_str()));
        }
    } else {
        window.set_voice_channel_name("".into());
    }
    let status = state.voice_status();
    window.set_voice_connected(status == crate::ui::state::VoiceStatus::Connected);
    window.set_voice_joining(status == crate::ui::state::VoiceStatus::Joining);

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
    window.set_activity_banner(SharedString::from(banner));
}

pub fn sync_connect(window: &MainWindow, state: &UiState) {
    let bookmarks: Vec<BookmarkItem> = state
        .bookmarks
        .iter()
        .map(|bm| BookmarkItem {
            name: SharedString::from(bm.label.as_str()),
            address: SharedString::from(bm.address.as_str()),
        })
        .collect();
    replace_model(window.get_bookmarks(), bookmarks, |model| {
        window.set_bookmarks(model)
    });
    window.set_status_text(SharedString::from(
        state
            .status_msg
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
    ));
    window.set_connecting(matches!(
        state.conn,
        ConnState::Connecting | ConnState::Reconnecting { .. }
    ));
    window.set_auto_reconnect(state.auto_reconnect);
    {
        use crate::ui::state::TrustPromptKind;
        let (kind, address, received, expected) = match &state.trust_prompt {
            None => (0, "", "", ""),
            Some(prompt) => (
                match prompt.kind {
                    TrustPromptKind::FirstUse => 1,
                    TrustPromptKind::FingerprintChanged => 2,
                    TrustPromptKind::IdentityChanged => 3,
                },
                prompt.address.as_str(),
                prompt.received.as_str(),
                prompt.expected.as_str(),
            ),
        };
        window.set_trust_kind(kind);
        window.set_trust_address(SharedString::from(address));
        window.set_trust_received(SharedString::from(
            vnox_client::net::trust::display_fingerprint(received),
        ));
        window.set_trust_expected(SharedString::from(
            vnox_client::net::trust::display_fingerprint(expected),
        ));
    }
    if let ConnState::Connected { ref node_name, .. } = state.conn {
        window.set_node_name(SharedString::from(node_name.as_str()));
    } else if matches!(state.conn, ConnState::Disconnected) {
        window.set_node_name(SharedString::from(""));
    }
}

pub fn sync_settings(window: &MainWindow, state: &UiState, own_pubkey: &str) {
    window.set_identity_pubkey(SharedString::from(own_pubkey));
    window.set_vault_enabled(state.vault_enabled);
    window.set_voice_bitrate(state.voice_bitrate);
    window.set_vad_mode(state.vad_mode as i32);
    window.set_volume(state.output_volume);
    window.set_noise_suppress(state.noise_suppress);
    window.set_noise_suppress_available(cfg!(feature = "rnnoise"));
    window.set_mic_test_running(state.mic_test_running);
    window.set_mic_test_level(state.mic_test_level);
    window.set_mic_test_error(state.mic_test_error.as_deref().unwrap_or("").into());
    window.set_local_speaking(state.local_speaking);
    window.set_sounds_enabled(state.sounds.enabled);
    window.set_sounds_volume(state.sounds.volume);
    window.set_sounds_voice_room(state.sounds.voice_room);
    window.set_sounds_messages(state.sounds.messages);
    window.set_sounds_mentions(state.sounds.mentions);
    window.set_settings_open(state.settings_open);
    window.set_input_device_index(state.mic_device as i32);
    window.set_output_device_index(state.output_device as i32);

    window.set_passphrase_error(SharedString::from(
        state
            .settings_passphrase_error
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
    ));

    window.set_export_output(SharedString::from(
        state.settings_export_output.as_deref().unwrap_or(""),
    ));
    window.set_export_error(SharedString::from(
        state
            .settings_export_error
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
    ));

    window.set_import_error(SharedString::from(
        state
            .settings_import_error
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default(),
    ));
}

pub fn sync_ui(
    window: &MainWindow,
    state: &UiState,
    own_user_id: &str,
    own_nickname: &str,
    own_pubkey: &str,
) {
    crate::ui::forum::sync(window, state, own_user_id);
    if let Some(account) = &state.central_account {
        if window.get_profile_display_name() == window.get_account_name() {
            window.set_profile_display_name(account.display_name.clone().into());
        }
        window.set_account_name(account.display_name.clone().into());
        window.set_profile_initials(initials(&account.display_name));
        let image = super::avatar::central::image(
            &state
                .avatar_path_for(own_user_id, own_user_id)
                .unwrap_or_default(),
        );
        window.set_has_avatar(image.size().width > 0);
        window.set_own_avatar(image);
    }
    let own_nickname = state
        .central_account
        .as_ref()
        .map(|account| account.display_name.as_str())
        .unwrap_or(own_nickname);
    sync_sidebar(window, state, own_nickname);
    sync_chat(window, state, own_user_id);
    sync_friends(window, state);
    sync_voice(window, state, own_user_id);
    sync_connect(window, state);
    sync_settings(window, state, own_pubkey);
}

#[cfg(test)]
mod avatar_model_tests {
    #[test]
    fn empty_avatars_do_not_replace_unchanged_message_and_member_models() {
        let message = super::MessageItem::default();
        assert!(super::same_message(
            &message,
            &super::MessageItem::default()
        ));
        let member = super::MemberItem::default();
        assert!(super::same_member(&member, &super::MemberItem::default()));
        let changed = super::MemberItem {
            has_avatar: true,
            ..Default::default()
        };
        assert!(!super::same_member(&member, &changed));
    }
}
