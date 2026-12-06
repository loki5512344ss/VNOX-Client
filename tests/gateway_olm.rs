//! Durable Olm lifecycle checks and an opt-in real, locally admitted gateway fixture.
pub use vnox_client::crypto;
pub use vnox_client::crypto::identity;
pub use vnox_client::net;
pub use vnox_client::proto;

#[path = "../src/net/dm/olm/mod.rs"]
#[allow(dead_code)]
mod olm_store;

#[path = "unit/olm_lifecycle.rs"]
mod lifecycle_tests;

#[path = "unit/olm_receive.rs"]
mod receive_tests;

#[cfg(debug_assertions)]
#[path = "unit/olm_gateway.rs"]
mod real_gateway;
