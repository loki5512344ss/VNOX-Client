//! Ephemeral channel webhook management. No credentials enter settings or Debug output.
mod state;
mod types;
pub use state::Controller;
pub use types::{Error, Form, Kind, Scope};
#[cfg(test)]
mod tests {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/unit/webhooks__tests.rs"
    ));
}
