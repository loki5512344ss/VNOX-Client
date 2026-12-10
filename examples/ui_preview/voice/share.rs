//! Offline source picker: reuse the real window without capture or network services.
use crate::generated::{BroadcastItem, MainWindow, ScreenShareWindow, Theme, VoiceState};
use slint::ComponentHandle;
#[path = "share/viewer.rs"]
mod viewer;

pub(super) fn prepare(
    main: &MainWindow,
    result: Result<ScreenShareWindow, slint::PlatformError>,
) -> Option<ScreenShareWindow> {
    if let Err(error) = viewer::bind(main) {
        tracing::warn!(%error, "Cannot create preview screen viewer");
    }
    match result {
        Ok(dialog) => {
            dialog.set_capable(false);
            Some(dialog)
        }
        Err(error) => {
            tracing::warn!(%error, "Cannot create preview capture window");
            None
        }
    }
}

pub(super) fn show(main: &MainWindow, dialog: &ScreenShareWindow) {
    let source = main.global::<Theme>();
    let target = dialog.global::<Theme>();
    target.set_bg_base(source.get_bg_base());
    target.set_bg_surface(source.get_bg_surface());
    target.set_bg_rail(source.get_bg_rail());
    target.set_bg_hover(source.get_bg_hover());
    target.set_bg_interactive(source.get_bg_interactive());
    target.set_bg_elevated(source.get_bg_elevated());
    target.set_selected(source.get_selected());
    target.set_border(source.get_border());
    target.set_accent(source.get_accent());
    target.set_text_primary(source.get_text_primary());
    target.set_text_secondary(source.get_text_secondary());
    target.set_text_muted(source.get_text_muted());
    target.set_text_disabled(source.get_text_disabled());
    target.set_danger(source.get_danger());
    target.set_success(source.get_success());
    target.set_font_size(source.get_font_size());
    target.set_on_accent(source.get_on_accent());
    if let Err(error) = dialog.show() {
        tracing::warn!(%error, "Cannot open preview capture window");
    }
}

/// Fixture variant with one person sharing their screen; the default room has no shares.
pub(super) fn seed(main: &MainWindow) {
    let rows = vec![BroadcastItem {
        id: "preview-maya".into(),
        user_id: "person-1".into(),
        name: "Maya Chen".into(),
    }];
    main.global::<VoiceState>()
        .set_broadcasts(crate::model(rows));
}
