pub(crate) mod model;
mod search;
pub(crate) use search::{moved_selection, search};
mod types;
pub(crate) use types::{SwitchCandidate, SwitchTarget};

#[cfg(test)]
#[path = "../../../../tests/unit/ui__nav__switcher__tests.rs"]
mod tests;
