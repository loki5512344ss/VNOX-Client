//! LNEx v5 chat and channel requests, results and pushed events.
use super::{
    Pending,
    wire::{channel_kind_text, channel_kind_to_wire, channel_list_item, channel_state},
};
use crate::proto::{
    types::{ChatMsg, NetCommand, NetEvent},
    v5::{self, client_frame::Body as Out, server_frame::Body as In},
};

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub(super) fn command_body(command: &NetCommand) -> Option<(Out, Pending)> {
    use NetCommand as Cmd;
    let pair = match command {
        Cmd::JoinChannel { channel_id } => (
            Out::JoinChannel(v5::JoinChannel {
                channel_id: channel_id.clone(),
            }),
            Pending::JoinChannel,
        ),
        Cmd::LeaveChannel { channel_id } => (
            Out::LeaveChannel(v5::LeaveChannel {
                channel_id: channel_id.clone(),
            }),
            Pending::LeaveChannel,
        ),
        Cmd::ChannelCreate {
            channel_id,
            channel_name,
            kind,
            guild_id,
            parent_id,
            position,
        } => (
            Out::CreateChannel(v5::CreateChannel {
                channel_id: channel_id.clone(),
                channel_name: channel_name.clone(),
                kind: channel_kind_to_wire(kind),
                guild_id: guild_id.clone(),
                parent_id: parent_id.clone(),
                position: *position,
            }),
            Pending::CreateChannel,
        ),
        Cmd::ChannelEdit {
            channel_id,
            channel_name,
            parent_id,
            position,
        } => (
            Out::EditChannel(v5::EditChannel {
                channel_id: channel_id.clone(),
                channel_name: channel_name.clone(),
                parent_id: parent_id.clone(),
                position: *position,
            }),
            Pending::EditChannel,
        ),
        Cmd::ChannelDelete { channel_id } => (
            Out::DeleteChannel(v5::DeleteChannel {
                channel_id: channel_id.clone(),
            }),
            Pending::DeleteChannel,
        ),
        Cmd::ChannelList => (
            Out::ListChannels(v5::ListChannels { guild_id: None }),
            Pending::ListChannels,
        ),
        Cmd::SendChat {
            channel_id,
            content,
            reply_to,
        } => (
            Out::SendChatMessage(v5::SendChatMessage {
                message_id: uuid::Uuid::new_v4().to_string(),
                channel_id: channel_id.clone(),
                content: content.clone(),
                timestamp: now_ms(),
                reply_to: reply_to.clone(),
            }),
            Pending::SendChatMessage,
        ),
        Cmd::ReactionAdd {
            channel_id,
            message_id,
            emoji,
        } => (
            Out::AddReaction(v5::AddReaction {
                message_id: message_id.clone(),
                channel_id: channel_id.clone(),
                emoji: emoji.clone(),
            }),
            Pending::AddReaction,
        ),
        Cmd::ReactionRemove {
            channel_id,
            message_id,
            emoji,
        } => (
            Out::RemoveReaction(v5::RemoveReaction {
                message_id: message_id.clone(),
                channel_id: channel_id.clone(),
                emoji: emoji.clone(),
            }),
            Pending::RemoveReaction,
        ),
        Cmd::MessageEdit {
            channel_id,
            message_id,
            content,
        } => (
            Out::EditMessage(v5::EditMessage {
                message_id: message_id.clone(),
                channel_id: channel_id.clone(),
                content: content.clone(),
            }),
            Pending::EditMessage,
        ),
        Cmd::MessageDelete {
            channel_id,
            message_id,
        } => (
            Out::DeleteMessage(v5::DeleteMessage {
                message_id: message_id.clone(),
                channel_id: channel_id.clone(),
            }),
            Pending::DeleteMessage,
        ),
        Cmd::TypingStart { channel_id } => (
            Out::StartTyping(v5::StartTyping {
                channel_id: channel_id.clone(),
            }),
            Pending::StartTyping,
        ),
        Cmd::ReadReceipt {
            channel_id,
            last_read_message_id,
        } => (
            Out::UpdateReadReceipt(v5::UpdateReadReceipt {
                channel_id: channel_id.clone(),
                last_read_message_id: last_read_message_id.clone(),
            }),
            Pending::UpdateReadReceipt,
        ),
        _ => return None,
    };
    Some(pair)
}

fn chat_message(message: v5::ChatMessage) -> NetEvent {
    NetEvent::ChatMessage {
        message_id: message.message_id,
        channel_id: message.channel_id,
        sender_id: message.sender_id.clone(),
        nickname: message.sender_id,
        content: message.content,
        timestamp: message.timestamp,
        reply_to: message.reply_to,
    }
}

fn chat_msg(message: v5::ChatMessage) -> ChatMsg {
    ChatMsg {
        message_id: message.message_id,
        sender_id: message.sender_id,
        content: message.content,
        timestamp: message.timestamp,
        reply_to: message.reply_to,
    }
}

pub(super) fn result_event(kind: &Pending, body: In) -> Option<Option<NetEvent>> {
    match (kind, body) {
        (Pending::JoinChannel, In::JoinChannelResult(result)) => {
            Some(result.channel.map(channel_state))
        }
        (Pending::LeaveChannel, In::LeaveChannelResult(_)) => Some(None),
        (Pending::CreateChannel, In::CreateChannelResult(result)) => {
            Some(result.channel.map(channel_state))
        }
        (Pending::DeleteChannel, In::DeleteChannelResult(_)) => Some(None),
        (Pending::EditChannel, In::EditChannelResult(_)) => Some(None),
        (Pending::ListChannels, In::ListChannelsResult(result)) => {
            Some(Some(NetEvent::ChannelListEvent {
                channels: result.channels.into_iter().map(channel_list_item).collect(),
            }))
        }
        (Pending::SendChatMessage, In::SendChatMessageResult(result)) => {
            Some(result.message.map(chat_message))
        }
        (Pending::AddReaction, In::AddReactionResult(_)) => Some(None),
        (Pending::RemoveReaction, In::RemoveReactionResult(_)) => Some(None),
        (Pending::EditMessage, In::EditMessageResult(_)) => Some(None),
        (Pending::DeleteMessage, In::DeleteMessageResult(_)) => Some(None),
        (Pending::StartTyping, In::StartTypingResult(_)) => Some(None),
        (Pending::UpdateReadReceipt, In::UpdateReadReceiptResult(_)) => Some(None),
        _ => None,
    }
}

pub(super) fn push_event(body: In) -> Option<NetEvent> {
    match body {
        In::ChatMessageEvent(event) => event.message.map(chat_message),
        In::ChatHistoryEvent(event) => Some(NetEvent::ChatHistory {
            channel_id: event.channel_id,
            messages: event.messages.into_iter().map(chat_msg).collect(),
        }),
        In::UserJoinEvent(event) => Some(NetEvent::UserJoin {
            channel_id: event.channel_id,
            user_id: event.user_id,
            nickname: event.nickname,
            account_id: event.account_id,
            avatar_url: event.avatar_url,
        }),
        In::UserLeaveEvent(event) => Some(NetEvent::UserLeave {
            channel_id: event.channel_id,
            user_id: event.user_id,
        }),
        In::ChannelCreatedEvent(event) => Some(NetEvent::ChannelCreated {
            channel_id: event.channel_id,
            channel_name: event.channel_name,
            kind: channel_kind_text(event.kind),
            guild_id: event.guild_id,
            parent_id: event.parent_id,
            position: event.position,
        }),
        In::ChannelEditedEvent(event) => Some(NetEvent::ChannelEdited {
            channel_id: event.channel_id,
            channel_name: event.channel_name,
            parent_id: event.parent_id,
            position: event.position,
        }),
        In::ChannelDeletedEvent(event) => Some(NetEvent::ChannelDeleted {
            channel_id: event.channel_id,
        }),
        In::ReactionAddedEvent(event) => Some(NetEvent::ReactionAdded {
            channel_id: event.channel_id,
            message_id: event.message_id,
            user_id: event.user_id,
            emoji: event.emoji,
        }),
        In::ReactionRemovedEvent(event) => Some(NetEvent::ReactionRemoved {
            channel_id: event.channel_id,
            message_id: event.message_id,
            user_id: event.user_id,
            emoji: event.emoji,
        }),
        In::MessageEditedEvent(event) => event.message.map(|message| NetEvent::MessageEdited {
            channel_id: message.channel_id,
            message_id: message.message_id,
            content: message.content,
            edited: message.edited,
        }),
        In::MessageDeletedEvent(event) => Some(NetEvent::MessageDeleted {
            channel_id: event.channel_id,
            message_id: event.message_id,
        }),
        In::TypingEvent(event) => Some(NetEvent::TypingStart {
            user_id: event.user_id,
            nickname: event.nickname,
            channel_id: event.channel_id,
        }),
        In::ReadReceiptEvent(event) => Some(NetEvent::ReadReceiptBroadcast {
            channel_id: event.channel_id,
            user_id: event.user_id,
            last_read_message_id: event.last_read_message_id,
        }),
        _ => None,
    }
}
