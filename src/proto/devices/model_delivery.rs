//! To-device delivery, opaque blob and media/invite client model types.
use crate::proto::v5;
use prost::alloc::{string::String, vec::Vec};

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceSend {
    #[prost(string, tag = "1")]
    pub recipient_account_id: String,
    #[prost(string, tag = "2")]
    pub recipient_device_id: String,
    #[prost(string, tag = "3")]
    pub algorithm: String,
    #[prost(uint32, tag = "4")]
    pub message_type: u32,
    #[prost(bytes = "vec", tag = "5")]
    pub ciphertext: Vec<u8>,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, PartialEq, ::prost::Message)]
pub struct ToDevicePull {
    #[prost(uint32, tag = "1")]
    pub limit: u32,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceAck {
    #[prost(string, repeated, tag = "1")]
    pub delivery_ids: Vec<String>,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceRequest {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(oneof = "to_device_request::Body", tags = "2, 3, 4")]
    pub body: Option<to_device_request::Body>,
}
pub mod to_device_request {
    #[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Oneof)]
    pub enum Body {
        #[prost(message, tag = "2")]
        Send(super::ToDeviceSend),
        #[prost(message, tag = "3")]
        Pull(super::ToDevicePull),
        #[prost(message, tag = "4")]
        Ack(super::ToDeviceAck),
    }
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceEnvelope {
    #[prost(string, tag = "1")]
    pub delivery_id: String,
    #[prost(string, tag = "2")]
    pub ordinal: String,
    #[prost(string, tag = "3")]
    pub sender_account_id: String,
    #[prost(string, tag = "4")]
    pub sender_device_id: String,
    #[prost(bytes = "vec", tag = "5")]
    pub sender_key: Vec<u8>,
    #[prost(string, tag = "6")]
    pub algorithm: String,
    #[prost(uint32, tag = "7")]
    pub message_type: u32,
    #[prost(bytes = "vec", tag = "8")]
    pub ciphertext: Vec<u8>,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceSendReply {
    #[prost(string, tag = "1")]
    pub delivery_id: String,
    #[prost(string, tag = "2")]
    pub ordinal: String,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ToDevicePullReply {
    #[prost(message, repeated, tag = "1")]
    pub messages: Vec<ToDeviceEnvelope>,
    #[prost(bool, tag = "2")]
    pub has_more: bool,
}
#[derive(Clone, Copy, PartialEq, ::prost::Message)]
pub struct ToDeviceAckReply {
    #[prost(uint32, tag = "1")]
    pub removed: u32,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceReply {
    #[prost(oneof = "to_device_reply::Body", tags = "1, 2, 3")]
    pub body: Option<to_device_reply::Body>,
}
pub mod to_device_reply {
    #[derive(Clone, PartialEq, ::prost::Oneof)]
    pub enum Body {
        #[prost(message, tag = "1")]
        Send(super::ToDeviceSendReply),
        #[prost(message, tag = "2")]
        Pull(super::ToDevicePullReply),
        #[prost(message, tag = "3")]
        Ack(super::ToDeviceAckReply),
    }
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct ToDeviceResult {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(oneof = "to_device_result::Outcome", tags = "2, 3")]
    pub outcome: Option<to_device_result::Outcome>,
}
pub mod to_device_result {
    #[derive(Clone, PartialEq, ::prost::Oneof)]
    pub enum Outcome {
        #[prost(message, tag = "2")]
        Result(super::ToDeviceReply),
        #[prost(message, tag = "3")]
        Error(crate::proto::v5::Error),
    }
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobPut {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(bytes = "vec", tag = "2")]
    pub ciphertext: Vec<u8>,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobGet {
    #[prost(string, tag = "1")]
    pub key: String,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobDelete {
    #[prost(string, tag = "1")]
    pub key: String,
}
#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobRequest {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(oneof = "opaque_blob_request::Body", tags = "2, 3, 4")]
    pub body: Option<opaque_blob_request::Body>,
}
pub mod opaque_blob_request {
    #[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Oneof)]
    pub enum Body {
        #[prost(message, tag = "2")]
        Put(super::OpaqueBlobPut),
        #[prost(message, tag = "3")]
        Get(super::OpaqueBlobGet),
        #[prost(message, tag = "4")]
        Delete(super::OpaqueBlobDelete),
    }
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobPutReply {
    #[prost(string, tag = "1")]
    pub key: String,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobGetReply {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(bytes = "vec", tag = "2")]
    pub ciphertext: Vec<u8>,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobDeleteReply {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(bool, tag = "2")]
    pub removed: bool,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobReply {
    #[prost(oneof = "opaque_blob_reply::Body", tags = "1, 2, 3")]
    pub body: Option<opaque_blob_reply::Body>,
}
pub mod opaque_blob_reply {
    #[derive(Clone, PartialEq, ::prost::Oneof)]
    pub enum Body {
        #[prost(message, tag = "1")]
        Put(super::OpaqueBlobPutReply),
        #[prost(message, tag = "2")]
        Get(super::OpaqueBlobGetReply),
        #[prost(message, tag = "3")]
        Delete(super::OpaqueBlobDeleteReply),
    }
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct OpaqueBlobResult {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(oneof = "opaque_blob_result::Outcome", tags = "2, 3")]
    pub outcome: Option<opaque_blob_result::Outcome>,
}
pub mod opaque_blob_result {
    #[derive(Clone, PartialEq, ::prost::Oneof)]
    pub enum Outcome {
        #[prost(message, tag = "2")]
        Result(super::OpaqueBlobReply),
        #[prost(message, tag = "3")]
        Error(crate::proto::v5::Error),
    }
}

pub fn envelope_from_v5(envelope: v5::ToDeviceEnvelope) -> ToDeviceEnvelope {
    ToDeviceEnvelope {
        delivery_id: envelope.delivery_id,
        ordinal: envelope.ordinal,
        sender_account_id: envelope.sender_account_id,
        sender_device_id: envelope.sender_device_id,
        sender_key: envelope.sender_key,
        algorithm: envelope.algorithm,
        message_type: envelope.message_type,
        ciphertext: envelope.ciphertext,
    }
}
