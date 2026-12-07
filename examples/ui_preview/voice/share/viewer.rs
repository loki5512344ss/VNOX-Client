//! Deterministic room entries demonstrate the existing viewer without media services.
use crate::generated::{BroadcastItem, MainWindow, ScreenViewerWindow, Theme, VoiceState};
use slint::{ComponentHandle, Model};

pub(super) fn bind(main: &MainWindow) -> Result<(), slint::PlatformError> {
    let viewer = ScreenViewerWindow::new()?;
    let weak = viewer.as_weak();
    viewer.on_stop_viewing(move || {
        if let Some(viewer) = weak.upgrade() {
            let _ = viewer.hide();
        }
    });
    let rows = vec![
        BroadcastItem {
            id: "preview-maya".into(),
            name: "Maya Chen".into(),
        },
        BroadcastItem {
            id: "preview-noah".into(),
            name: "Noah Rivera".into(),
        },
    ];
    main.global::<VoiceState>()
        .set_broadcasts(crate::model(rows));
    let weak = main.as_weak();
    main.global::<VoiceState>().on_watch_broadcast(move |id| {
        let Some(main) = weak.upgrade() else { return };
        let voice = main.global::<VoiceState>();
        let Some(stream) = voice.get_broadcasts().iter().find(|stream| stream.id == id) else {
            return;
        };
        let source = main.global::<Theme>();
        let target = viewer.global::<Theme>();
        target.set_bg_rail(source.get_bg_rail());
        target.set_bg_hover(source.get_bg_hover());
        target.set_bg_interactive(source.get_bg_interactive());
        target.set_selected(source.get_selected());
        target.set_accent(source.get_accent());
        target.set_text_primary(source.get_text_primary());
        target.set_text_secondary(source.get_text_secondary());
        target.set_text_muted(source.get_text_muted());
        target.set_danger(source.get_danger());
        target.set_font_size(source.get_font_size());
        target.set_on_accent(source.get_on_accent());
        viewer.set_publisher(stream.name);
        viewer.set_audio_enabled(true);
        voice.set_broadcast_error("".into());
        if let Err(error) = viewer.show() {
            tracing::warn!(%error, "Cannot open preview broadcast viewer");
        }
    });
    Ok(())
}
