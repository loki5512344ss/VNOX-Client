//! Typed LNEx v5 request state, request correlation and push mapping.
use std::collections::{HashMap, HashSet, VecDeque};

use anyhow::Result;
use tokio::sync::mpsc;

use crate::proto::{
    framing::{self, RawPacket},
    types::{NetCommand, NetEvent},
    v5::ClientFrame,
};

mod chat;
mod social;
mod wire;

const SEEN_MESSAGES_LIMIT: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pending {
    StartDm,
    SendDm,
    GetDmHistory,
    AckDmRead,
    ExchangeE2eeDmKey,
    AckE2eeDmKeyExchange,
    SendE2eeDm,
    GetE2eeDmHistory,
    RequestFriend,
    AcceptFriend,
    DeclineFriend,
    RemoveFriend,
    ListFriends,
    BlockUser(String),
    UnblockUser(String),
    ListBlocks,
    UpdatePresence,
    JoinChannel,
    LeaveChannel,
    CreateChannel,
    DeleteChannel,
    EditChannel,
    ListChannels,
    SendChatMessage,
    AddReaction,
    RemoveReaction,
    EditMessage,
    DeleteMessage,
    StartTyping,
    UpdateReadReceipt,
}

impl Pending {
    fn is_chat(&self) -> bool {
        matches!(
            self,
            Self::JoinChannel
                | Self::LeaveChannel
                | Self::CreateChannel
                | Self::DeleteChannel
                | Self::EditChannel
                | Self::ListChannels
                | Self::SendChatMessage
                | Self::AddReaction
                | Self::RemoveReaction
                | Self::EditMessage
                | Self::DeleteMessage
                | Self::StartTyping
                | Self::UpdateReadReceipt
        )
    }
}

/// Outstanding typed requests keyed by the frame request id.
#[derive(Default)]
pub struct State {
    pending: HashMap<u64, Pending>,
    seen_messages: HashSet<String>,
    seen_order: VecDeque<String>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    /// Encode and send one typed command. Returns `false` when the command
    /// belongs to another group and no wire bytes were written.
    pub async fn write_command(
        &mut self,
        _negotiated: crate::net::dm::devices::Negotiated,
        stream: &mut (impl tokio::io::AsyncWrite + Unpin),
        seq: &mut u32,
        command: &NetCommand,
        _events: &mpsc::Sender<NetEvent>,
    ) -> Result<bool> {
        let Some((body, pending)) =
            social::command_body(command).or_else(|| chat::command_body(command))
        else {
            return Ok(false);
        };
        let request_id = framing::next_request_id(seq)?;
        framing::send_client_frame(
            stream,
            &ClientFrame {
                request_id,
                body: Some(body),
            },
        )
        .await?;
        self.pending.insert(request_id, pending);
        Ok(true)
    }

    /// Match one incoming frame to a pending request or a pushed event.
    pub fn incoming(&mut self, packet: &RawPacket) -> Option<NetEvent> {
        if let Some(error) = &packet.error {
            self.pending.remove(&packet.request_id);
            let normalized = crate::proto::error::normalize(error);
            return Some(NetEvent::Error {
                code: normalized.code as u32,
                message: normalized.message,
            });
        }
        let body = packet.typed.clone()?;
        if packet.request_id == 0 {
            if let Some(event) = social::push_event(body.clone()) {
                return Some(event);
            }
            let event = chat::push_event(body)?;
            return self.record_chat(event);
        }
        let kind = self.pending.get(&packet.request_id)?.clone();
        let event = if kind.is_chat() {
            chat::result_event(&kind, body)?
        } else {
            social::result_event(&kind, body)?
        };
        self.pending.remove(&packet.request_id);
        event.and_then(|event| self.record_chat(event))
    }

    fn record_chat(&mut self, event: NetEvent) -> Option<NetEvent> {
        if let NetEvent::ChatMessage { message_id, .. } = &event
            && !message_id.is_empty()
        {
            if self.seen_messages.contains(message_id) {
                return None;
            }
            if self.seen_order.len() == SEEN_MESSAGES_LIMIT
                && let Some(old) = self.seen_order.pop_front()
            {
                self.seen_messages.remove(&old);
            }
            self.seen_order.push_back(message_id.clone());
            self.seen_messages.insert(message_id.clone());
        }
        Some(event)
    }
}
