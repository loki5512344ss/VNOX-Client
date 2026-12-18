//! LNEx v5 social requests, results and pushed events.
use crate::proto::{
    types::{ChatMsg, NetEvent},
    v5::{self, client_frame::Body as Out, server_frame::Body as In},
};

use super::{
    Pending,
    wire::{activity_text, activity_to_wire, presence_status_text, presence_status_to_wire},
};

pub(super) fn command_body(
    command: &crate::proto::types::NetCommand,
) -> Option<(Out, Pending)> {
    use crate::proto::types::NetCommand as Cmd;
    let pair = match command {
        Cmd::DmStart { target_user_id } => (
            Out::StartDm(v5::StartDm {
                target_user_id: target_user_id.clone(),
            }),
            Pending::StartDm,
        ),
        Cmd::DmSend { dm_id, content } => (
            Out::SendDm(v5::SendDm {
                dm_id: dm_id.clone(),
                content: content.clone(),
            }),
            Pending::SendDm,
        ),
        Cmd::DmSearch { dm_id, query } => (
            Out::GetDmHistory(v5::GetDmHistory {
                dm_id: dm_id.clone(),
                search_query: (!query.is_empty()).then(|| query.clone()),
                limit: None,
            }),
            Pending::GetDmHistory,
        ),
        Cmd::DmReadAck { dm_id } => (
            Out::AckDmRead(v5::AckDmRead {
                dm_id: dm_id.clone(),
            }),
            Pending::AckDmRead,
        ),
        Cmd::E2eeDmKeyExchange {
            dm_id,
            e2ee_public_key,
        } => (
            Out::ExchangeE2eeDmKey(v5::ExchangeE2eeDmKey {
                dm_id: dm_id.clone(),
                e2ee_public_key: e2ee_public_key.clone(),
            }),
            Pending::ExchangeE2eeDmKey,
        ),
        Cmd::E2eeDmKeyExchangeAck { dm_id } => (
            Out::AckE2eeDmKeyExchange(v5::AckE2eeDmKeyExchange {
                dm_id: dm_id.clone(),
            }),
            Pending::AckE2eeDmKeyExchange,
        ),
        Cmd::E2eeDmSend { dm_id, ciphertext } => (
            Out::SendE2eeDm(v5::SendE2eeDm {
                dm_id: dm_id.clone(),
                ciphertext: ciphertext.clone(),
            }),
            Pending::SendE2eeDm,
        ),
        Cmd::E2eeDmHistory { dm_id, limit } => (
            Out::GetE2eeDmHistory(v5::GetE2eeDmHistory {
                dm_id: dm_id.clone(),
                limit: *limit,
            }),
            Pending::GetE2eeDmHistory,
        ),
        Cmd::PresenceUpdate {
            status,
            activity,
            activity_text,
            ..
        } => (
            Out::UpdatePresence(v5::UpdatePresence {
                status: presence_status_to_wire(status),
                activity_type: activity_to_wire(activity.as_deref()),
                activity_text: activity_text.clone(),
            }),
            Pending::UpdatePresence,
        ),
        Cmd::FriendRequest { target_user_id } => (
            Out::RequestFriend(v5::RequestFriend {
                to_user_id: target_user_id.clone(),
            }),
            Pending::RequestFriend,
        ),
        Cmd::FriendAccept { user_id } => (
            Out::AcceptFriend(v5::AcceptFriend {
                from_user_id: user_id.clone(),
            }),
            Pending::AcceptFriend,
        ),
        Cmd::FriendDecline { user_id } => (
            Out::DeclineFriend(v5::DeclineFriend {
                from_user_id: user_id.clone(),
            }),
            Pending::DeclineFriend,
        ),
        Cmd::FriendRemove { user_id } => (
            Out::RemoveFriend(v5::RemoveFriend {
                user_id: user_id.clone(),
            }),
            Pending::RemoveFriend,
        ),
        Cmd::FriendList => (Out::ListFriends(v5::ListFriends {}), Pending::ListFriends),
        Cmd::BlockUser { user_id } => (
            Out::BlockUser(v5::BlockUser {
                user_id: user_id.clone(),
            }),
            Pending::BlockUser(user_id.clone()),
        ),
        Cmd::UnblockUser { user_id } => (
            Out::UnblockUser(v5::UnblockUser {
                user_id: user_id.clone(),
            }),
            Pending::UnblockUser(user_id.clone()),
        ),
        Cmd::BlockList => (Out::ListBlocks(v5::ListBlocks {}), Pending::ListBlocks),
        _ => return None,
    };
    Some(pair)
}

fn dm_message(message: v5::DmMessage) -> ChatMsg {
    ChatMsg {
        message_id: String::new(),
        sender_id: message.sender_id,
        content: message.content,
        timestamp: message.timestamp,
        reply_to: None,
    }
}

pub(super) fn result_event(kind: &Pending, body: In) -> Option<Option<NetEvent>> {
    let event = match (kind, body) {
        (Pending::StartDm, In::StartDmResult(result)) => Some(Some(NetEvent::DmStart {
            dm_id: result.dm_id,
            other_user_id: result.other_user_id,
            other_account_id: result.other_account_id,
            other_nickname: result.other_nickname,
            messages: result.messages.into_iter().map(dm_message).collect(),
            unread_count: result.unread_count,
        })),
        (Pending::SendDm, In::SendDmResult(result)) => Some(Some(NetEvent::DmMessage {
            dm_id: result.dm_id,
            sender_id: result.sender_id,
            content: result.content,
            timestamp: result.timestamp,
        })),
        (Pending::GetDmHistory, In::GetDmHistoryResult(result)) => {
            Some(Some(NetEvent::DmHistory {
                dm_id: result.dm_id,
                messages: result.messages.into_iter().map(dm_message).collect(),
            }))
        }
        (Pending::AckDmRead, In::AckDmReadResult(_)) => Some(None),
        (Pending::ExchangeE2eeDmKey, In::ExchangeE2eeDmKeyResult(result)) => {
            Some(Some(NetEvent::E2eeDmKeyExchangeAck { dm_id: result.dm_id }))
        }
        (Pending::AckE2eeDmKeyExchange, In::AckE2eeDmKeyExchangeResult(_)) => Some(None),
        (Pending::SendE2eeDm, In::SendE2eeDmResult(result)) => {
            Some(Some(NetEvent::E2eeDmMessage {
                dm_id: result.dm_id,
                sender_id: result.sender_id,
                ciphertext: result.ciphertext,
                timestamp: result.timestamp,
            }))
        }
        (Pending::GetE2eeDmHistory, In::GetE2eeDmHistoryResult(result)) => {
            Some(Some(NetEvent::E2eeDmHistory {
                dm_id: result.dm_id,
                messages: result.messages,
            }))
        }
        (Pending::RequestFriend, In::RequestFriendResult(_)) => Some(None),
        (Pending::AcceptFriend, In::AcceptFriendResult(_)) => Some(None),
        (Pending::DeclineFriend, In::DeclineFriendResult(_)) => Some(None),
        (Pending::RemoveFriend, In::RemoveFriendResult(_)) => Some(None),
        (Pending::ListFriends, In::ListFriendsResult(result)) => {
            Some(Some(NetEvent::FriendList {
                friends: result
                    .friends
                    .into_iter()
                    .map(|friend| crate::proto::types::FriendInfo {
                        user_id: friend.user_id,
                        nickname: friend.nickname,
                        status: presence_status_text(friend.status),
                        since: friend.since,
                    })
                    .collect(),
            }))
        }
        (Pending::BlockUser(user_id), In::BlockUserResult(_)) => {
            Some(Some(NetEvent::BlockedUser {
                user_id: user_id.clone(),
            }))
        }
        (Pending::UnblockUser(user_id), In::UnblockUserResult(_)) => {
            Some(Some(NetEvent::UnblockedUser {
                user_id: user_id.clone(),
            }))
        }
        (Pending::ListBlocks, In::ListBlocksResult(result)) => {
            Some(Some(NetEvent::BlockList {
                blocked: result.blocked,
            }))
        }
        (Pending::UpdatePresence, In::UpdatePresenceResult(_)) => Some(None),
        _ => None,
    };
    event
}

pub(super) fn push_event(body: In) -> Option<NetEvent> {
    match body {
        In::DmMessageEvent(event) => Some(NetEvent::DmMessage {
            dm_id: event.dm_id,
            sender_id: event.sender_id,
            content: event.content,
            timestamp: event.timestamp,
        }),
        In::E2eeDmKeyExchangeEvent(event) => Some(NetEvent::E2eeDmKeyExchange {
            dm_id: event.dm_id,
            e2ee_public_key: event.e2ee_public_key,
        }),
        In::E2eeDmKeyExchangeAckEvent(event) => {
            Some(NetEvent::E2eeDmKeyExchangeAck { dm_id: event.dm_id })
        }
        In::E2eeDmMessageEvent(event) => Some(NetEvent::E2eeDmMessage {
            dm_id: event.dm_id,
            sender_id: event.sender_id,
            ciphertext: event.ciphertext,
            timestamp: event.timestamp,
        }),
        In::FriendEvent(event) => match v5::FriendEventType::try_from(event.event).ok()? {
            v5::FriendEventType::RequestReceived => Some(NetEvent::FriendRequested {
                user_id: event.user_id,
                nickname: event.nickname.unwrap_or_default(),
            }),
            v5::FriendEventType::RequestAccepted => Some(NetEvent::FriendAccepted {
                user_id: event.user_id,
                nickname: event.nickname.unwrap_or_default(),
            }),
            v5::FriendEventType::FriendRemoved => Some(NetEvent::FriendRemoved {
                user_id: event.user_id,
            }),
            v5::FriendEventType::Unspecified => None,
        },
        In::PresenceEvent(event) => Some(NetEvent::PresenceUpdated {
            user_id: event.user_id,
            status: presence_status_text(event.status),
            custom_status: None,
            activity: activity_text(event.activity_type),
        }),
        _ => None,
    }
}
