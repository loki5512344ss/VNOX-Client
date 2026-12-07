//! Durable Olm lifecycle checks and an opt-in real, locally admitted gateway fixture.
pub use vnox_client::crypto;
pub use vnox_client::crypto::identity;
pub use vnox_client::net;
pub use vnox_client::proto;

#[path = "../../../src/net/dm/olm/mod.rs"]
#[allow(
    dead_code,
    reason = "This target reuses a production module while exercising only its relevant API."
)]
mod olm_store;

#[path = "../../unit/olm/lifecycle/tests/mod.rs"]
mod lifecycle_tests;

#[path = "../../unit/olm/receive/tests/mod.rs"]
mod receive_tests;

#[cfg(debug_assertions)]
#[path = "../../unit/olm/gateway/tests/mod.rs"]
mod real_gateway;
