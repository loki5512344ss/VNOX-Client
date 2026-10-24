//! Ephemeral channel webhook management. No credentials enter settings or Debug output.
mod controller;
pub use controller::{Controller, Error, Form, Kind, Scope};
#[cfg(test)]
mod tests;
