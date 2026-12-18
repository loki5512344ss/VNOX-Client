//! Typed LNEx v5 request state, request correlation and push mapping.
use std::collections::HashMap;

use anyhow::Result;
use tokio::sync::mpsc;

use crate::proto::{
    framing::{self, RawPacket},
    types::{NetCommand, NetEvent},
    v5::ClientFrame,
};

mod social;
mod wire;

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
}

/// Outstanding typed social requests keyed by the frame request id.
#[derive(Default)]
pub struct State {
    pending: HashMap<u64, Pending>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    /// Encode and send one typed social request. Returns `false` when the command
    /// belongs to another group and no wire bytes were written.
    pub async fn write_command(
        &mut self,
        _negotiated: crate::net::dm::devices::Negotiated,
        stream: &mut (impl tokio::io::AsyncWrite + Unpin),
        seq: &mut u32,
        command: &NetCommand,
        _events: &mpsc::Sender<NetEvent>,
    ) -> Result<bool> {
        let Some((body, pending)) = social::command_body(command) else {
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
            return social::push_event(body);
        }
        let kind = self.pending.get(&packet.request_id)?.clone();
        let event = social::result_event(&kind, body)?;
        self.pending.remove(&packet.request_id);
        event
    }
}
