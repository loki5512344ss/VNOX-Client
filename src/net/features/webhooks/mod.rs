//! Ephemeral channel webhook management. No credentials enter settings or Debug output.
mod state;
mod types;
pub use state::Controller;
pub use types::{Error, Form, Kind, Scope};
#[cfg(test)]
#[path = "../../../../tests/unit/webhooks/tests.rs"]
mod tests;
