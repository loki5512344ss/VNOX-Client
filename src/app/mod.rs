mod bindings;
mod lifecycle;
mod state;
mod tick;

#[cfg(test)]
pub(crate) use bindings::wire_signals;
pub(crate) use lifecycle::run;
pub use state::AppState;
