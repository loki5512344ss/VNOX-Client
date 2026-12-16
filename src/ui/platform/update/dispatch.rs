use super::events::status_handle;
use crate::ui::home::events::social_handle;
use crate::ui::state::UiState;
use vnox_client::net::NetHandle;
use vnox_client::proto::types::NetEvent;
pub(in crate::ui) fn process_net_event(ui: &mut UiState, net: &NetHandle, event: NetEvent) {
    match &event {
        NetEvent::ProfileUpdated(_)
        | NetEvent::ChannelState { .. }
        | NetEvent::ChannelCreated { .. }
        | NetEvent::ChannelEdited { .. }
        | NetEvent::ChannelDeleted { .. }
        | NetEvent::ChannelListEvent { .. }
        | NetEvent::ChatMessage { .. }
        | NetEvent::ChatHistory { .. }
        | NetEvent::UserJoin { .. }
        | NetEvent::UserLeave { .. }
        | NetEvent::Error { .. }
        | NetEvent::ProfileWarning { .. }
        | NetEvent::ReactionAdded { .. }
        | NetEvent::ReactionRemoved { .. }
        | NetEvent::MessageEdited { .. }
        | NetEvent::MessageDeleted { .. }
        | NetEvent::DmStart { .. }
        | NetEvent::DmMessage { .. }
        | NetEvent::DmHistory { .. }
        | NetEvent::ReadReceiptBroadcast { .. }
        | NetEvent::UserColor { .. } => chat_handle(ui, net, event),

        NetEvent::GuildList { .. }
        | NetEvent::GuildCreated { .. }
        | NetEvent::GuildDeleted { .. }
        | NetEvent::GuildMemberJoined { .. }
        | NetEvent::GuildMemberLeft { .. }
        | NetEvent::GuildMemberKicked { .. }
        | NetEvent::InviteCreated { .. }
        | NetEvent::InviteAccepted { .. }
        | NetEvent::InviteDeleted { .. }
        | NetEvent::RoleCreated { .. }
        | NetEvent::RoleDeleted { .. }
        | NetEvent::GuildAuditLog { .. }
        | NetEvent::GuildMemberList { .. }
        | NetEvent::GuildRoleList { .. }
        | NetEvent::FriendList { .. }
        | NetEvent::FriendRequested { .. }
        | NetEvent::FriendAccepted { .. }
        | NetEvent::FriendRemoved { .. }
        | NetEvent::BlockList { .. }
        | NetEvent::BlockedUser { .. }
        | NetEvent::UnblockedUser { .. } => social_handle(ui, event),

        NetEvent::LatencyUpdate { .. }
        | NetEvent::TypingStart { .. }
        | NetEvent::PresenceSync { .. }
        | NetEvent::PresenceUpdated { .. } => status_handle(ui, net, event),

        NetEvent::VoiceRevoked { .. }
        | NetEvent::AttachmentResult(_)
        | NetEvent::MediaEvent(_)
        | NetEvent::WebhookResult(_)
        | NetEvent::WebhookList(_)
        | NetEvent::ForumResult(_)
        | NetEvent::ForumChanged(_)
        | NetEvent::AccountRequired
        | NetEvent::InviteResult { .. }
        | NetEvent::NodeSettingsResult { .. }
        | NetEvent::WebhookError(_) => unreachable!("handled before generic UI dispatch"),
        NetEvent::OlmReady { .. }
        | NetEvent::OlmSendFailed { .. }
        | NetEvent::OlmSendState { .. }
        | NetEvent::OlmIdentityChanged { .. }
        | NetEvent::OlmTrustResult { .. }
        | NetEvent::OlmSendRejected { .. }
        | NetEvent::OlmUnavailable { .. }
        | NetEvent::OlmMessage { .. }
        | NetEvent::OlmWarning { .. }
        | NetEvent::DeviceResult(_)
        | NetEvent::ToDeviceResult(_)
        | NetEvent::OpaqueBlobResult(_)
        | NetEvent::MediaSessionResult(_)
        | NetEvent::Connected { .. }
        | NetEvent::Disconnected { .. }
        | NetEvent::TrustProblem(_)
        | NetEvent::Reconnecting { .. }
        | NetEvent::VoicePacket { .. }
        | NetEvent::E2eeDmKeyExchange { .. }
        | NetEvent::E2eeDmKeyExchangeAck { .. }
        | NetEvent::E2eeDmMessage { .. }
        | NetEvent::E2eeDmHistory { .. } => {}
    }
}
pub(in crate::ui) fn chat_handle(ui: &mut UiState, net: &NetHandle, event: NetEvent) {
    match &event {
        NetEvent::ChannelCreated { .. }
        | NetEvent::ChannelDeleted { .. }
        | NetEvent::ChannelEdited { .. }
        | NetEvent::ChannelListEvent { .. }
        | NetEvent::ChannelState { .. }
        | NetEvent::UserJoin { .. }
        | NetEvent::UserLeave { .. } => crate::ui::nav::events::handle(ui, net, event),
        _ => crate::ui::chat::events::handle(ui, net, event),
    }
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui/update/channel_creation_regressions/tests.rs"]
mod channel_creation_regressions;

#[cfg(test)]
#[path = "../../../../tests/unit/ui/update/profile_warning_regressions/tests.rs"]
mod profile_warning_regressions;

#[cfg(test)]
#[path = "../../../../tests/unit/ui/update/first_join_avatar_tests/tests.rs"]
mod first_join_avatar_tests;
