//! Capability-gated LNEx v5 device, delivery, blob and media-session requests.
//! Responses are correlated by the echoed frame `request_id`.
use std::collections::HashMap;

use anyhow::{Result, bail};
use tokio::sync::mpsc;

use super::{
    device_validate::{command_body, valid_body, valid_uuid},
    device_wire::{self, PendingKind},
};
use crate::proto::{
    devices::{self, local_error},
    framing::{self, RawPacket},
    payloads::PID_ERROR,
    types::{NetCommand, NetEvent},
    v5::{ClientFrame, ErrorCode},
};

/// Capabilities negotiated for the authenticated connection.
#[derive(Debug, Clone, Copy, Default)]
pub struct Negotiated {
    pub device_delivery: bool,
    pub livekit_voice: bool,
    pub channel_structure: bool,
    pub forums: bool,
}

impl Negotiated {
    pub fn all() -> Self {
        Self {
            device_delivery: true,
            livekit_voice: true,
            channel_structure: true,
            forums: true,
        }
    }
}

/// Outstanding requests keyed by the wire frame request id.
#[derive(Default)]
pub struct State {
    pending: HashMap<u64, PendingKind>,
}

impl State {
    pub fn new() -> Self {
        Self::default()
    }

    /// Validate and send one typed v5 command. Local capability/validation
    /// failures emit a correlated result and write no wire bytes.
    pub async fn write_command(
        &mut self,
        negotiated: Negotiated,
        stream: &mut (impl tokio::io::AsyncWrite + Unpin),
        seq: &mut u32,
        command: &NetCommand,
        events: &mpsc::Sender<NetEvent>,
    ) -> Result<()> {
        let Some((body, kind)) = command_body(command) else {
            bail!("expected device command");
        };
        let inner_id = kind.request_id().map(str::to_owned);
        let valid_id = inner_id.as_deref().is_none_or(valid_uuid);
        let event_id = inner_id.clone().filter(|_| valid_id);
        let capability_error = match &kind {
            PendingKind::MediaSession if !negotiated.livekit_voice => Some((
                "LiveKit voice was not negotiated",
                ErrorCode::CapabilityRequired,
            )),
            PendingKind::Device(_) | PendingKind::Delivery(_) | PendingKind::Blob(_)
                if !negotiated.device_delivery =>
            {
                Some((
                    "gateway does not support device delivery",
                    ErrorCode::CapabilityRequired,
                ))
            }
            _ => None,
        };
        let error = if let Some((message, code)) = capability_error {
            Some((code, message))
        } else if !valid_id || body.as_ref().is_none_or(|body| !valid_body(body)) {
            Some((ErrorCode::InvalidRequest, "invalid device request"))
        } else {
            None
        };
        if let Some((code, message)) = error {
            let event_kind = match &kind {
                PendingKind::Device(_) => PendingKind::Device(event_id.unwrap_or_default()),
                PendingKind::Delivery(_) => PendingKind::Delivery(event_id.unwrap_or_default()),
                PendingKind::Blob(_) => PendingKind::Blob(event_id.unwrap_or_default()),
                PendingKind::MediaSession => PendingKind::MediaSession,
            };
            let event = device_wire::error_event(&event_kind, local_error(code, message));
            let _ = events.send(event).await;
            return Ok(());
        }
        let frame_id = match inner_id.as_deref() {
            Some(id) => {
                let frame_id = devices::frame_request_id(id)
                    .ok_or_else(|| anyhow::anyhow!("invalid request id"))?;
                *seq = seq
                    .checked_add(1)
                    .ok_or_else(|| anyhow::anyhow!("request_id exhausted; reconnect required"))?;
                frame_id
            }
            None => framing::next_request_id(seq)?,
        };
        let body = body.ok_or_else(|| anyhow::anyhow!("missing request body"))?;
        framing::send_client_frame(
            stream,
            &ClientFrame {
                request_id: frame_id,
                body: Some(body),
            },
        )
        .await?;
        self.pending.insert(frame_id, kind);
        Ok(())
    }

    /// Correlate one incoming frame by its echoed `request_id` and decode its body.
    pub fn incoming(&mut self, packet: &RawPacket) -> Option<NetEvent> {
        if let Some(error) = packet.error.clone() {
            if packet.packet_id != PID_ERROR {
                return None;
            }
            let kind = self.pending.remove(&packet.request_id)?;
            return Some(device_wire::error_event(&kind, error));
        }
        let body = packet.typed.clone()?;
        let kind = self.pending.get(&packet.request_id)?;
        let event = device_wire::result_event(kind, body)?;
        self.pending.remove(&packet.request_id);
        Some(event)
    }
}

/// Borrowed transport for sending typed device commands from session code.
pub struct Writer<'a, W> {
    pub state: &'a mut State,
    pub negotiated: Negotiated,
    pub stream: &'a mut W,
    pub seq: &'a mut u32,
    pub events: &'a mpsc::Sender<NetEvent>,
}

impl<W: tokio::io::AsyncWrite + Unpin> Writer<'_, W> {
    pub async fn write_command(&mut self, command: &NetCommand) -> Result<()> {
        self.state
            .write_command(self.negotiated, self.stream, self.seq, command, self.events)
            .await
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/net/phase1/tests/mod.rs"]
mod tests;
