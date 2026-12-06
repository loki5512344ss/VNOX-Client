// LNEx protobuf payload aliases. Schema: protocol/lnex.proto.
pub type HelloPayload = crate::proto::wire::Hello;
pub type AuthPayload = crate::proto::wire::Auth;
pub type SessionPayload = crate::proto::wire::Session;
pub type PingPayload = crate::proto::wire::Ping;
pub type PongPayload = crate::proto::wire::Pong;
pub type JoinChannelPayload = crate::proto::wire::JoinChannel;
pub type LeaveChannelPayload = crate::proto::wire::LeaveChannel;
pub type ChannelStatePayload = crate::proto::wire::ChannelState;
pub type ChannelCreatePayload = crate::proto::wire::ChannelCreate;
pub type ChannelEditPayload = crate::proto::wire::ChannelEdit;
pub type ChannelDeletePayload = crate::proto::wire::ChannelDelete;
pub type ChannelListPayload = crate::proto::wire::ChannelList;
pub type ChannelListItem = crate::proto::wire::ChannelListItem;
pub type WireMember = crate::proto::wire::MemberInfo;
pub type ChatMessagePayload = crate::proto::wire::ChatMessage;
pub type ChatHistoryPayload = crate::proto::wire::ChatHistory;
pub type ReactionPayload = crate::proto::wire::ReactionPayload;
pub type MessageEditPayload = crate::proto::wire::MessageEdit;
pub type MessageDeletePayload = crate::proto::wire::MessageDelete;
pub type UserJoinPayload = crate::proto::wire::UserJoin;
pub type UserLeavePayload = crate::proto::wire::UserLeave;
pub type ErrorPayload = crate::proto::wire::Error;

pub use crate::proto::wire::Disconnect;
pub use crate::proto::wire::ReadReceipt;
pub use crate::proto::wire::ReadReceiptBroadcast;
pub use crate::proto::wire::TypingBroadcast;
pub use crate::proto::wire::TypingStart;
