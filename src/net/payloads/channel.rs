// LNEx protobuf payload aliases. Schema: protocol/lnex.proto.
pub type HelloPayload = crate::net::wire::Hello;
pub type AuthPayload = crate::net::wire::Auth;
pub type SessionPayload = crate::net::wire::Session;
pub type PingPayload = crate::net::wire::Ping;
pub type PongPayload = crate::net::wire::Pong;
pub type JoinChannelPayload = crate::net::wire::JoinChannel;
pub type LeaveChannelPayload = crate::net::wire::LeaveChannel;
pub type ChannelStatePayload = crate::net::wire::ChannelState;
pub type ChannelCreatePayload = crate::net::wire::ChannelCreate;
pub type ChannelEditPayload = crate::net::wire::ChannelEdit;
pub type ChannelDeletePayload = crate::net::wire::ChannelDelete;
pub type ChannelListPayload = crate::net::wire::ChannelList;
pub type ChannelListItem = crate::net::wire::ChannelListItem;
pub type WireMember = crate::net::wire::MemberInfo;
pub type ChatMessagePayload = crate::net::wire::ChatMessage;
pub type ChatHistoryPayload = crate::net::wire::ChatHistory;
pub type ReactionPayload = crate::net::wire::ReactionPayload;
pub type MessageEditPayload = crate::net::wire::MessageEdit;
pub type MessageDeletePayload = crate::net::wire::MessageDelete;
pub type UserJoinPayload = crate::net::wire::UserJoin;
pub type UserLeavePayload = crate::net::wire::UserLeave;
pub type ErrorPayload = crate::net::wire::Error;

pub use crate::net::wire::{
    Disconnect, ReadReceipt, ReadReceiptBroadcast, TypingBroadcast, TypingStart,
};
