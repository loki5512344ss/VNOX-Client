pub(crate) mod model;
mod search;
pub(crate) use search::{moved_selection, search};
mod types;
pub(crate) use types::{SwitchCandidate, SwitchTarget};

#[cfg(test)]
#[path = "../../../../tests/unit/ui/nav/switcher/tests.rs"]
mod tests;
