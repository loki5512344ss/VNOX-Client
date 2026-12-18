// LNEx protobuf payload aliases. Schema: protocol/lnex.proto and protocol/legacy.proto.
pub type HelloPayload = crate::proto::wire::Hello;
pub type AuthPayload = crate::proto::wire::Auth;
pub type SessionPayload = crate::proto::wire::Session;
pub type PingPayload = crate::proto::wire::Ping;
pub type PongPayload = crate::proto::wire::Pong;
pub type ErrorPayload = crate::proto::wire::Error;

pub use crate::proto::wire::Disconnect;
