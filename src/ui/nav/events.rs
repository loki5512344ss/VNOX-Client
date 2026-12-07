use crate::ui::state::{UiState, VoiceUiState};
use vnox_client::net::NetHandle;
use vnox_client::proto::types::{NetCommand, NetEvent};
/// Empty ChannelState is also the create acknowledgement, not permission to join/capture.
pub(in crate::ui) fn channel_state_confirms_join(
    ui: &UiState,
    id: &str,
    kind: &str,
    has_members: bool,
) -> bool {
    if kind == "voice" {
        ui.pending_voice_join.as_deref() == Some(id) || ui.voice_target.as_deref() == Some(id)
    } else {
        has_members
    }
}
pub(in crate::ui) fn handle(ui: &mut UiState, net: &NetHandle, event: NetEvent) {
    match event {
        NetEvent::ChannelState {
            channel_id,
            channel_name,
            kind,
            members,
            guild_id,
            parent_id,
            position,
            ..
        } => {
            let joined = channel_state_confirms_join(ui, &channel_id, &kind, !members.is_empty());
            let mut mems: Vec<String> = members
                .iter()
                .map(|m| {
                    ui.user_names.insert(m.user_id.clone(), m.nickname.clone());
                    ui.member_profiles.insert(
                        m.user_id.clone(),
                        (m.account_id.clone(), m.avatar_url.clone()),
                    );
                    m.user_id.clone()
                })
                .collect();
            if kind == "voice" && !joined {
                // Ignore queued acknowledgements after a local leave/cancel.
                mems.clear();
            }
            if let Some(ch) = ui.channels.iter_mut().find(|c| c.id == channel_id) {
                ch.members = mems;
                ch.name = channel_name.clone();
                ch.parent_id = parent_id.clone();
                ch.position = position;
                if guild_id.is_some() {
                    ch.guild_id = guild_id.clone();
                }
            } else {
                ui.channels.push(crate::ui::state::Channel {
                    id: channel_id.clone(),
                    name: channel_name,
                    kind: kind.clone(),
                    guild_id: guild_id.clone(),
                    parent_id,
                    position,
                    members: mems,
                });
            }
            if kind == "voice" && joined {
                // The gateway stops sending membership events for the previous room.
                // Do not present that now-stale snapshot as its current occupants.
                if let Some(previous) = ui.voice_target.as_deref()
                    && previous != channel_id
                    && let Some(channel) = ui.channels.iter_mut().find(|ch| ch.id == previous)
                {
                    channel.members.clear();
                }
                ui.voice_target = Some(channel_id.clone());
                if ui.pending_voice_join.as_deref() == Some(channel_id.as_str()) {
                    ui.pending_voice_join = None;
                }
                // A newly acknowledged join is also an explicit retry after an audio error.
                if matches!(ui.voice, VoiceUiState::Error(_)) {
                    ui.voice = VoiceUiState::Off;
                }
            } else if kind != "voice"
                && joined
                && ui.active_channel.is_none()
                && ui.active_dm_id.is_none()
            {
                ui.select_text_channel(channel_id.clone());
            }
            if joined {
                let net = net.clone();
                let ch_id = channel_id;
                tokio::spawn(async move {
                    if let Some(guild_id) = guild_id {
                        net.send(NetCommand::GuildMemberListFetch { guild_id })
                            .await;
                    }
                    net.send(NetCommand::ReadReceipt {
                        channel_id: ch_id,
                        last_read_message_id: uuid::Uuid::new_v4().to_string(),
                    })
                    .await;
                });
            }
        }
        NetEvent::ChannelCreated {
            channel_id,
            channel_name,
            kind,
            guild_id,
            parent_id,
            position,
        } => {
            if !ui.channels.iter().any(|c| c.id == channel_id) {
                ui.channels.push(crate::ui::state::Channel {
                    id: channel_id,
                    name: channel_name,
                    kind,
                    guild_id,
                    parent_id,
                    position,
                    members: Vec::new(),
                });
            }
        }
        NetEvent::ChannelEdited {
            channel_id,
            channel_name,
            parent_id,
            position,
        } => {
            if let Some(channel) = ui
                .channels
                .iter_mut()
                .find(|channel| channel.id == channel_id)
            {
                channel.name = channel_name;
                if let Some(parent) = parent_id {
                    channel.parent_id = (!parent.is_empty()).then_some(parent);
                }
                if let Some(position) = position {
                    channel.position = position;
                }
            }
        }
        NetEvent::ChannelDeleted { channel_id } => {
            ui.channels.retain(|c| c.id != channel_id);
            if ui.active_channel.as_deref() == Some(&channel_id) {
                ui.active_channel = ui.channels.first().map(|c| c.id.clone());
            }
            ui.messages.remove(&channel_id);
            if ui.voice_target.as_deref() == Some(&channel_id) {
                ui.voice_target = None;
                ui.showing_voice = false;
            }
        }
        NetEvent::ChannelListEvent { channels } => {
            let old: std::collections::HashMap<String, crate::ui::state::Channel> =
                std::mem::take(&mut ui.channels)
                    .into_iter()
                    .map(|c| (c.id.clone(), c))
                    .collect();
            ui.channels = channels
                .into_iter()
                .map(|c| {
                    let members = old
                        .get(&c.channel_id)
                        .map(|o| o.members.clone())
                        .unwrap_or_default();
                    crate::ui::state::Channel {
                        id: c.channel_id,
                        name: c.channel_name,
                        kind: c.kind,
                        guild_id: c.guild_id,
                        parent_id: c.parent_id,
                        position: c.position,
                        members,
                    }
                })
                .collect();
            if ui.active_channel.is_none()
                && ui.active_dm_id.is_none()
                && !ui.browsing_dms
                && let Some(id) = ui
                    .channels
                    .iter()
                    .find(|c| c.kind == "text")
                    .map(|c| c.id.clone())
            {
                ui.select_text_channel(id.clone());
                let net = net.clone();
                tokio::spawn(async move {
                    net.send(NetCommand::JoinChannel { channel_id: id }).await;
                });
            }
        }
        NetEvent::UserJoin {
            channel_id,
            user_id,
            nickname,
            account_id,
            avatar_url,
        } => {
            ui.member_profiles
                .insert(user_id.clone(), (account_id, avatar_url));
            ui.user_names.insert(user_id.clone(), nickname.clone());
            let voice_subscribed = channel_state_confirms_join(ui, &channel_id, "voice", false);
            if let Some(ch) = ui.channels.iter_mut().find(|c| c.id == channel_id)
                && (ch.kind != "voice" || voice_subscribed)
                && !ch.members.contains(&user_id)
            {
                ch.members.push(user_id);
            }
        }
        NetEvent::UserLeave {
            channel_id,
            user_id,
        } => {
            if let Some(ch) = ui.channels.iter_mut().find(|c| c.id == channel_id) {
                ch.members.retain(|m| m != &user_id);
            }
        }
        _ => {}
    }
}
