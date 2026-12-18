//! LNEx v5 control framing: a 4-byte big-endian length followed by one protobuf
//! `ClientFrame` or `ServerFrame`. Not-yet-migrated messages travel in `LegacyPacket`.

use anyhow::{Context, Result, bail};
use prost::Message;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::proto::payloads::{PID_DISCONNECT, PID_ERROR, PID_PONG};
use crate::proto::v5::{self, ClientFrame, LegacyPacket, ServerFrame, client_frame, server_frame};
use crate::proto::{error as v5_error, wire};

/// A session payload exposed to the rest of the client after hiding the v5 envelope.
#[derive(Debug, Clone)]
pub struct RawPacket {
    pub packet_id: u16,
    pub payload: Vec<u8>,
    /// Echoed `ServerFrame.request_id`; zero for pushed events.
    pub request_id: u64,
    /// Present when the frame carried a typed v5 `Error` body.
    pub error: Option<v5::Error>,
    /// Present when the frame carried a migrated typed v5 response body.
    pub typed: Option<server_frame::Body>,
}

/// Allocate the next nonzero request id for this connection (counter starts at 1).
pub fn next_request_id(counter: &mut u32) -> Result<u64> {
    let next = counter
        .checked_add(1)
        .ok_or_else(|| anyhow::anyhow!("request_id exhausted; reconnect required"))?;
    *counter = next;
    Ok(u64::from(next))
}

pub async fn read_frame(stream: &mut (impl AsyncRead + Unpin)) -> Result<Vec<u8>> {
    let mut prefix = [0u8; 4];
    stream
        .read_exact(&mut prefix)
        .await
        .context("connection closed before frame length")?;
    let len = v5::frame::parse_frame_len(prefix)?;
    let mut body = vec![0u8; len];
    stream
        .read_exact(&mut body)
        .await
        .context("connection closed inside frame")?;
    Ok(body)
}

pub async fn write_frame(stream: &mut (impl AsyncWrite + Unpin), body: &[u8]) -> Result<()> {
    let framed = v5::frame::encode_frame(body)?;
    stream.write_all(&framed).await?;
    Ok(())
}

pub async fn read_client_frame(stream: &mut (impl AsyncRead + Unpin)) -> Result<ClientFrame> {
    let body = read_frame(stream).await?;
    ClientFrame::decode(body.as_slice()).context("invalid ClientFrame")
}

pub async fn send_client_frame(
    stream: &mut (impl AsyncWrite + Unpin),
    frame: &ClientFrame,
) -> Result<()> {
    write_frame(stream, &frame.encode_to_vec()).await
}

pub async fn read_server_frame(stream: &mut (impl AsyncRead + Unpin)) -> Result<ServerFrame> {
    let body = read_frame(stream).await?;
    ServerFrame::decode(body.as_slice()).context("invalid ServerFrame")
}

pub async fn send_server_frame(
    stream: &mut (impl AsyncWrite + Unpin),
    frame: &ServerFrame,
) -> Result<()> {
    write_frame(stream, &frame.encode_to_vec()).await
}

/// Wrap a legacy packet in a v5 client frame with the next nonzero request id.
pub fn encode_frame(id: u16, seq: &mut u32, payload: &[u8]) -> Result<Vec<u8>> {
    let request_id = next_request_id(seq)?;
    let frame = ClientFrame {
        request_id,
        body: Some(client_frame::Body::Legacy(LegacyPacket {
            packet_id: u32::from(id),
            payload: payload.to_vec(),
        })),
    };
    Ok(v5::frame::encode_frame(&frame.encode_to_vec())?)
}

/// Decode a client legacy frame produced by [`encode_frame`].
pub fn decode_frame(bytes: &[u8]) -> Result<RawPacket> {
    anyhow::ensure!(bytes.len() >= 4, "frame too short");
    let prefix: [u8; 4] = bytes[..4]
        .try_into()
        .map_err(|_| anyhow::anyhow!("invalid frame length prefix"))?;
    let len = v5::frame::parse_frame_len(prefix)?;
    let end = 4 + len;
    anyhow::ensure!(bytes.len() >= end, "truncated frame");
    let frame = ClientFrame::decode(&bytes[4..end]).context("invalid ClientFrame")?;
    let Some(client_frame::Body::Legacy(legacy)) = frame.body else {
        bail!("expected a legacy client frame body");
    };
    let packet_id = u16::try_from(legacy.packet_id).context("legacy packet id out of range")?;
    Ok(RawPacket {
        packet_id,
        payload: legacy.payload,
        request_id: frame.request_id,
        error: None,
        typed: None,
    })
}

pub async fn read(stream: &mut (impl AsyncRead + Unpin)) -> Result<RawPacket> {
    server_frame_to_packet(read_server_frame(stream).await?)
}

pub async fn write(
    stream: &mut (impl AsyncWrite + Unpin),
    id: u16,
    seq: &mut u32,
    payload: &[u8],
) -> Result<()> {
    let frame = encode_frame(id, seq, payload)?;
    stream.write_all(&frame).await?;
    Ok(())
}

fn server_frame_to_packet(frame: ServerFrame) -> Result<RawPacket> {
    let request_id = frame.request_id;
    match frame.body {
        Some(server_frame::Body::Legacy(legacy)) => {
            let packet_id =
                u16::try_from(legacy.packet_id).context("legacy packet id out of range")?;
            Ok(RawPacket {
                packet_id,
                payload: legacy.payload,
                request_id,
                error: None,
                typed: None,
            })
        }
        Some(server_frame::Body::Pong(pong)) => Ok(RawPacket {
            packet_id: PID_PONG,
            payload: wire::encode(&wire::Pong {
                timestamp: pong.timestamp,
            })?,
            request_id,
            error: None,
            typed: None,
        }),
        Some(server_frame::Body::Disconnect(disconnect)) => Ok(RawPacket {
            packet_id: PID_DISCONNECT,
            payload: wire::encode(&wire::Disconnect {
                reason: disconnect.reason,
            })?,
            request_id,
            error: None,
            typed: None,
        }),
        Some(server_frame::Body::Error(error)) => {
            let normalized = v5_error::normalize(&error);
            let payload = wire::encode(&wire::Error {
                code: normalized.code as u32,
                message: normalized.message.clone(),
            })?;
            Ok(RawPacket {
                packet_id: PID_ERROR,
                payload,
                request_id,
                error: Some(normalized),
                typed: None,
            })
        }
        Some(
            body @ (server_frame::Body::RegisterDeviceResult(_)
            | server_frame::Body::ListDevicesResult(_)
            | server_frame::Body::PublishPrekeysResult(_)
            | server_frame::Body::ClaimPrekeyResult(_)
            | server_frame::Body::CountPrekeysResult(_)
            | server_frame::Body::SendToDeviceResult(_)
            | server_frame::Body::PullToDeviceResult(_)
            | server_frame::Body::AckToDeviceResult(_)
            | server_frame::Body::PutBlobResult(_)
            | server_frame::Body::GetBlobResult(_)
            | server_frame::Body::DeleteBlobResult(_)
            | server_frame::Body::BindInviteResult(_)
            | server_frame::Body::MediaSession(_)),
        ) => {
            anyhow::ensure!(
                body.encoded_len() <= 1_048_576,
                "device response exceeds byte limit"
            );
            Ok(RawPacket {
                packet_id: 0,
                payload: Vec::new(),
                request_id,
                error: None,
                typed: Some(body),
            })
        }
        Some(
            body @ (server_frame::Body::StartDmResult(_)
            | server_frame::Body::SendDmResult(_)
            | server_frame::Body::GetDmHistoryResult(_)
            | server_frame::Body::AckDmReadResult(_)
            | server_frame::Body::ExchangeE2eeDmKeyResult(_)
            | server_frame::Body::AckE2eeDmKeyExchangeResult(_)
            | server_frame::Body::SendE2eeDmResult(_)
            | server_frame::Body::GetE2eeDmHistoryResult(_)
            | server_frame::Body::RequestFriendResult(_)
            | server_frame::Body::AcceptFriendResult(_)
            | server_frame::Body::DeclineFriendResult(_)
            | server_frame::Body::RemoveFriendResult(_)
            | server_frame::Body::ListFriendsResult(_)
            | server_frame::Body::BlockUserResult(_)
            | server_frame::Body::UnblockUserResult(_)
            | server_frame::Body::ListBlocksResult(_)
            | server_frame::Body::UpdatePresenceResult(_)
            | server_frame::Body::SyncPresenceResult(_)
            | server_frame::Body::DmMessageEvent(_)
            | server_frame::Body::E2eeDmKeyExchangeEvent(_)
            | server_frame::Body::E2eeDmKeyExchangeAckEvent(_)
            | server_frame::Body::E2eeDmMessageEvent(_)
            | server_frame::Body::FriendEvent(_)
            | server_frame::Body::PresenceEvent(_)
            | server_frame::Body::ChatMessageEvent(_)
            | server_frame::Body::SendChatMessageResult(_)
            | server_frame::Body::ChatHistoryEvent(_)
            | server_frame::Body::JoinChannelResult(_)
            | server_frame::Body::UserJoinEvent(_)
            | server_frame::Body::UserLeaveEvent(_)
            | server_frame::Body::TypingEvent(_)
            | server_frame::Body::ReadReceiptEvent(_)
            | server_frame::Body::StartTypingResult(_)
            | server_frame::Body::UpdateReadReceiptResult(_)
            | server_frame::Body::AddReactionResult(_)
            | server_frame::Body::RemoveReactionResult(_)
            | server_frame::Body::ReactionAddedEvent(_)
            | server_frame::Body::ReactionRemovedEvent(_)
            | server_frame::Body::MessageEditedEvent(_)
            | server_frame::Body::MessageDeletedEvent(_)
            | server_frame::Body::EditMessageResult(_)
            | server_frame::Body::DeleteMessageResult(_)
            | server_frame::Body::LeaveChannelResult(_)
            | server_frame::Body::CreateChannelResult(_)
            | server_frame::Body::DeleteChannelResult(_)
            | server_frame::Body::EditChannelResult(_)
            | server_frame::Body::ListChannelsResult(_)
            | server_frame::Body::ChannelCreatedEvent(_)
            | server_frame::Body::ChannelEditedEvent(_)
            | server_frame::Body::ChannelDeletedEvent(_)
            | server_frame::Body::VoiceStateEvent(_)),
        ) => Ok(RawPacket {
            packet_id: 0,
            payload: Vec::new(),
            request_id,
            error: None,
            typed: Some(body),
        }),
        Some(server_frame::Body::ServerHello(_)) | Some(server_frame::Body::Session(_)) => {
            bail!("unexpected handshake frame on an authenticated session")
        }
        Some(_) => bail!("unsupported ServerFrame body"),
        None => bail!("unknown or empty ServerFrame body"),
    }
}

pub mod io;

#[cfg(test)]
#[path = "../../../tests/unit/net/framing/mod/tests.rs"]
mod tests;
