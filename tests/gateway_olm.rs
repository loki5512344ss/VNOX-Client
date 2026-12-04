//! Durable Olm lifecycle checks and an opt-in real, locally admitted gateway fixture.
pub use vnox_client::{e2ee, identity, net};

#[path = "../src/net/olm/mod.rs"]
#[allow(dead_code)]
mod lifecycle;

#[path = "unit/olm_lifecycle.rs"]
mod lifecycle_tests;

#[path = "unit/olm_receive.rs"]
mod receive_tests;

#[cfg(debug_assertions)]
#[path = "unit/olm_gateway.rs"]
mod real_gateway;
