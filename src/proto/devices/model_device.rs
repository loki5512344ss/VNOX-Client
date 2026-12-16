//! Device registration, directory and prekey model types.
use crate::proto::v5;
use prost::alloc::{string::String, vec::Vec};

macro_rules! stored {
    ($(#[$meta:meta])* pub struct $name:ident { $($fields:tt)* }) => {
        #[derive(serde::Serialize, serde::Deserialize)]
        #[derive(Clone, PartialEq, ::prost::Message)]
        $(#[$meta])*
        pub struct $name { $($fields)* }
    };
}

stored! {
    /// Public Olm identity keys for one device.
    pub struct DeviceBundle {
        #[prost(bytes = "vec", tag = "1")]
        pub identity_ed25519: Vec<u8>,
        #[prost(bytes = "vec", tag = "2")]
        pub identity_curve25519: Vec<u8>,
    }
}
stored! {
    /// Account-bound public device directory entry.
    pub struct PublicDevice {
        #[prost(string, tag = "1")]
        pub account_id: String,
        #[prost(string, tag = "2")]
        pub device_id: String,
        #[prost(message, optional, tag = "3")]
        pub bundle: Option<DeviceBundle>,
    }
}
stored! {
    /// Public one-time prekey offered to peers.
    pub struct PublicPrekey {
        #[prost(string, tag = "1")]
        pub key_id: String,
        #[prost(bytes = "vec", tag = "2")]
        pub key: Vec<u8>,
    }
}
stored! {
    /// Register the local device identity bundle.
    pub struct DeviceRegister {
        #[prost(message, optional, tag = "1")]
        pub bundle: Option<DeviceBundle>,
    }
}
stored! {
    /// List the public devices of one account.
    pub struct DeviceList {
        #[prost(string, tag = "1")]
        pub account_id: String,
    }
}
stored! {
    /// Publish a strictly ordered batch of one-time prekeys.
    pub struct DevicePublishPrekeys {
        #[prost(message, repeated, tag = "1")]
        pub prekeys: Vec<PublicPrekey>,
    }
}
stored! {
    /// Claim one one-time prekey for a target device.
    pub struct DeviceClaimPrekey {
        #[prost(string, tag = "1")]
        pub account_id: String,
        #[prost(string, tag = "2")]
        pub device_id: String,
    }
}
stored! {
    /// Ask how many public one-time prekeys are available.
    pub struct DevicePrekeyCount {}
}
stored! {
    /// Durable client device operation correlated by its canonical UUID.
    pub struct DeviceRequest {
        #[prost(string, tag = "1")]
        pub request_id: String,
        #[prost(oneof = "device_request::Body", tags = "2, 3, 4, 5, 6")]
        pub body: Option<device_request::Body>,
    }
}
pub mod device_request {
    #[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq, ::prost::Oneof)]
    pub enum Body {
        #[prost(message, tag = "2")]
        Register(super::DeviceRegister),
        #[prost(message, tag = "3")]
        List(super::DeviceList),
        #[prost(message, tag = "4")]
        PublishPrekeys(super::DevicePublishPrekeys),
        #[prost(message, tag = "5")]
        ClaimPrekey(super::DeviceClaimPrekey),
        #[prost(message, tag = "6")]
        PrekeyCount(super::DevicePrekeyCount),
    }
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DeviceRegisterReply {
    #[prost(message, optional, tag = "1")]
    pub device: Option<PublicDevice>,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DeviceListReply {
    #[prost(message, repeated, tag = "1")]
    pub devices: Vec<PublicDevice>,
}
#[derive(Clone, Copy, PartialEq, ::prost::Message)]
pub struct DevicePublishPrekeysReply {
    #[prost(uint32, tag = "1")]
    pub available: u32,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DeviceClaimPrekeyReply {
    #[prost(message, optional, tag = "1")]
    pub device: Option<PublicDevice>,
    #[prost(message, optional, tag = "2")]
    pub prekey: Option<PublicPrekey>,
}
#[derive(Clone, Copy, PartialEq, ::prost::Message)]
pub struct DevicePrekeyCountReply {
    #[prost(uint32, tag = "1")]
    pub available: u32,
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DeviceReply {
    #[prost(oneof = "device_reply::Body", tags = "1, 2, 3, 4, 5")]
    pub body: Option<device_reply::Body>,
}
pub mod device_reply {
    #[derive(Clone, PartialEq, ::prost::Oneof)]
    pub enum Body {
        #[prost(message, tag = "1")]
        Register(super::DeviceRegisterReply),
        #[prost(message, tag = "2")]
        List(super::DeviceListReply),
        #[prost(message, tag = "3")]
        PublishPrekeys(super::DevicePublishPrekeysReply),
        #[prost(message, tag = "4")]
        ClaimPrekey(super::DeviceClaimPrekeyReply),
        #[prost(message, tag = "5")]
        PrekeyCount(super::DevicePrekeyCountReply),
    }
}
#[derive(Clone, PartialEq, ::prost::Message)]
pub struct DeviceResult {
    #[prost(string, tag = "1")]
    pub request_id: String,
    #[prost(oneof = "device_result::Outcome", tags = "2, 3")]
    pub outcome: Option<device_result::Outcome>,
}
pub mod device_result {
    #[derive(Clone, PartialEq, ::prost::Oneof)]
    pub enum Outcome {
        #[prost(message, tag = "2")]
        Result(super::DeviceReply),
        #[prost(message, tag = "3")]
        Error(crate::proto::v5::Error),
    }
}

pub fn public_device_to_v5(device: PublicDevice) -> v5::PublicDevice {
    v5::PublicDevice {
        account_id: device.account_id,
        device_id: device.device_id,
        bundle: device.bundle.map(|bundle| v5::DeviceBundle {
            identity_ed25519: bundle.identity_ed25519,
            identity_curve25519: bundle.identity_curve25519,
        }),
    }
}

pub fn public_device_from_v5(device: v5::PublicDevice) -> PublicDevice {
    PublicDevice {
        account_id: device.account_id,
        device_id: device.device_id,
        bundle: device.bundle.map(bundle_from_v5),
    }
}

pub fn prekey_from_v5(key: v5::PublicPrekey) -> PublicPrekey {
    PublicPrekey {
        key_id: key.key_id,
        key: key.key,
    }
}

pub fn bundle_from_v5(bundle: v5::DeviceBundle) -> DeviceBundle {
    DeviceBundle {
        identity_ed25519: bundle.identity_ed25519,
        identity_curve25519: bundle.identity_curve25519,
    }
}
