//! Durable device-addressed Olm encryption for LNEx Phase 2.
//!
//! Every crypto mutation commits an encrypted snapshot before exposing requests
//! or decrypted messages. Public directory key pinning is not peer verification.

mod disk;
mod store;

pub use store::{OlmMessage, OlmStore};
