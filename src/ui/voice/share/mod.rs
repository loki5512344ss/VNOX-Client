use crate::ui::slint::{MainWindow, ScreenShareWindow};
use slint::ComponentHandle;

#[cfg(any(test, all(target_os = "linux", feature = "screen-capture")))]
mod messages;
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
mod native;
mod palette;
use palette::sync_palette;
#[cfg(all(target_os = "linux", feature = "screen-capture"))]
use palette::sync_viewer_palette;
/// Register the screen preview window; unsupported builds explain their capability.
pub fn wire(
    main: &MainWindow,
    state: &std::rc::Rc<std::cell::RefCell<crate::AppState>>,
) -> Result<(), slint::PlatformError> {
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    let _ = state;
    let dialog = ScreenShareWindow::new()?;
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    let controller = native::Controller::new(main, dialog.clone_strong(), state)?;
    let main_weak = main.as_weak();
    main.global::<crate::ui::slint::VoiceState>()
        .on_open_screen_share(move || {
            if let Some(main) = main_weak.upgrade() {
                sync_palette(&main, &dialog);
            }
            #[cfg(all(target_os = "linux", feature = "screen-capture"))]
            controller.refresh();
            if let Err(error) = dialog.show() {
                tracing::warn!(%error, "Cannot open capture window");
            }
        });
    Ok(())
}

/// Forward authenticated media events from the existing network/UI event pump.
pub fn on_event(event: vnox_client::proto::wire::MediaEvent) {
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    native::route(event);
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    let _ = event;
}

/// Fail pending/active media explicitly when the authenticated gateway rejects control.
pub fn on_error(error: &str) {
    #[cfg(all(target_os = "linux", feature = "screen-capture"))]
    native::reject(error);
    #[cfg(not(all(target_os = "linux", feature = "screen-capture")))]
    let _ = error;
}

#[cfg(test)]
#[path = "../../../../tests/unit/ui__media__window_tests.rs"]
mod window_tests;
