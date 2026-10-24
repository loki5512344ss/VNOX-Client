mod friends;
mod guild;

use crate::net::wire;
use anyhow::Result;

use crate::identity::Identity;
use crate::net::{crypto::SessionCrypto, framing, payloads::*, types::NetCommand};

use super::core::now_ms;

pub async fn handle_cmd(
    cmd: NetCommand,
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    seq: &mut u32,
    crypto: &SessionCrypto,
    identity: &Identity,
) -> Result<()> {
    match cmd {
        NetCommand::MediaControl(message) => {
            framing::io::write_encrypted(
                stream,
                PID_MEDIA_CONTROL,
                seq,
                &wire::encode(&message)?,
                crypto,
            )
            .await?;
        }
        NetCommand::Webhook { operation, request } => {
            framing::io::write_encrypted(
                stream,
                operation.packet_id(),
                seq,
                &wire::encode(&request)?,
                crypto,
            )
            .await?;
        }
        cmd @ (NetCommand::GuildCreate { .. }
        | NetCommand::GuildDelete { .. }
        | NetCommand::GuildList
        | NetCommand::GuildJoin { .. }
        | NetCommand::GuildLeave { .. }
        | NetCommand::InviteCreate { .. }
        | NetCommand::InviteAccept { .. }
        | NetCommand::InviteDelete { .. }
        | NetCommand::RoleCreate { .. }
        | NetCommand::RoleDelete { .. }
        | NetCommand::GuildMemberKick { .. }
        | NetCommand::GuildAuditLogFetch { .. }
        | NetCommand::GuildMemberListFetch { .. }
        | NetCommand::GuildRoleAssign { .. }
        | NetCommand::GuildRoleUnassign { .. }
        | NetCommand::GuildRoleListFetch { .. }) => {
            guild::handle_cmd(cmd, stream, seq, crypto).await?
        }

        cmd @ (NetCommand::PresenceUpdate { .. }
        | NetCommand::FriendRequest { .. }
        | NetCommand::FriendAccept { .. }
        | NetCommand::FriendDecline { .. }
        | NetCommand::FriendRemove { .. }
        | NetCommand::FriendList
        | NetCommand::BlockUser { .. }
        | NetCommand::UnblockUser { .. }
        | NetCommand::BlockList) => friends::handle_cmd(cmd, stream, seq, crypto).await?,

        NetCommand::ReactionAdd {
            channel_id,
            message_id,
            emoji,
        } => {
            let payload = wire::encode(&ReactionPayload {
                message_id,
                channel_id,
                emoji,
                user_id: String::new(),
            })?;
            framing::io::write_encrypted(stream, PID_MESSAGE_REACTION_ADD, seq, &payload, crypto)
                .await?;
        }
        NetCommand::ReactionRemove {
            channel_id,
            message_id,
            emoji,
        } => {
            let payload = wire::encode(&ReactionPayload {
                message_id,
                channel_id,
                emoji,
                user_id: String::new(),
            })?;
            framing::io::write_encrypted(
                stream,
                PID_MESSAGE_REACTION_REMOVE,
                seq,
                &payload,
                crypto,
            )
            .await?;
        }
        NetCommand::MessageEdit {
            channel_id,
            message_id,
            content,
        } => {
            let payload = wire::encode(&MessageEditPayload {
                message_id,
                channel_id,
                content,
            })?;
            framing::io::write_encrypted(stream, PID_MESSAGE_EDIT, seq, &payload, crypto).await?;
        }
        NetCommand::MessageDelete {
            channel_id,
            message_id,
        } => {
            let payload = wire::encode(&MessageDeletePayload {
                message_id,
                channel_id,
            })?;
            framing::io::write_encrypted(stream, PID_MESSAGE_DELETE, seq, &payload, crypto).await?;
        }
        NetCommand::DmStart { target_user_id } => {
            let payload = wire::encode(&DmStartPayload { target_user_id })?;
            framing::io::write_encrypted(stream, PID_DM_START, seq, &payload, crypto).await?;
        }
        NetCommand::DmSend { dm_id, content } => {
            let msg = DmMessagePayload {
                dm_id,
                sender_id: identity.pubkey_hex.clone(),
                content,
                timestamp: now_ms(),
            };
            framing::io::write_encrypted(stream, PID_DM_MESSAGE, seq, &wire::encode(&msg)?, crypto)
                .await?;
        }
        NetCommand::TypingStart { channel_id } => {
            let payload = wire::encode(&TypingStart { channel_id })?;
            framing::io::write_encrypted(stream, PID_TYPING_START, seq, &payload, crypto).await?;
        }
        NetCommand::DmReadAck { dm_id } => {
            let payload = wire::encode(&crate::net::wire::DmReadAck { dm_id })?;
            framing::io::write_encrypted(stream, PID_DM_READ_ACK, seq, &payload, crypto).await?;
        }
        NetCommand::DmSearch { dm_id, query } => {
            let payload = wire::encode(&DmHistoryPayload {
                dm_id,
                messages: vec![],
                search_query: if query.is_empty() { None } else { Some(query) },
                limit: None,
            })?;
            framing::io::write_encrypted(stream, PID_DM_HISTORY, seq, &payload, crypto).await?;
        }
        NetCommand::E2eeDmKeyExchange {
            dm_id,
            e2ee_public_key,
        } => {
            let payload = wire::encode(&E2eeDmKeyExchangePayload {
                dm_id,
                e2ee_public_key,
            })?;
            framing::io::write_encrypted(stream, PID_E2EE_DM_KEY_EXCHANGE, seq, &payload, crypto)
                .await?;
        }
        NetCommand::E2eeDmKeyExchangeAck { dm_id } => {
            let payload = wire::encode(&E2eeDmKeyExchangeAckPayload { dm_id })?;
            framing::io::write_encrypted(
                stream,
                PID_E2EE_DM_KEY_EXCHANGE_ACK,
                seq,
                &payload,
                crypto,
            )
            .await?;
        }
        NetCommand::E2eeDmSend { dm_id, ciphertext } => {
            let msg = E2eeDmMessagePayload {
                dm_id,
                sender_id: identity.pubkey_hex.clone(),
                ciphertext,
                timestamp: now_ms(),
            };
            framing::io::write_encrypted(
                stream,
                PID_E2EE_DM_MESSAGE,
                seq,
                &wire::encode(&msg)?,
                crypto,
            )
            .await?;
        }
        NetCommand::E2eeDmHistory { dm_id, limit } => {
            let payload = wire::encode(&E2eeDmHistoryPayload {
                dm_id,
                messages: vec![],
                limit,
            })?;
            framing::io::write_encrypted(stream, PID_E2EE_DM_HISTORY, seq, &payload, crypto)
                .await?;
        }
        _ => {}
    }
    Ok(())
}
