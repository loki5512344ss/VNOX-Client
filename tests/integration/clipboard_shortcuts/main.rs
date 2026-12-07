// Exercise the vendored backend's policy in ordinary workspace CI as well as
// its own unit tests; dependency unit tests are not run by cargo test here.
#[path = "../../../patches/i-slint-backend-winit/keyboard_shortcuts.rs"]
mod keyboard_shortcuts;
