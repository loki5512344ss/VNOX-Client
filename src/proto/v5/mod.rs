//! LNEx v5 core: schema types, frame codec, error and capability helpers and the signed
//! handshake byte layout. The contract is `VNOX-Documentation/agent/protocol/v5.md`.
#![allow(
    clippy::large_enum_variant,
    reason = "Generated v5 envelope mirrors the server schema including not-yet-migrated groups."
)]

pub mod codes;
pub mod frame;
pub mod transcript;

include!(concat!(env!("OUT_DIR"), "/lnex.v5.rs"));
