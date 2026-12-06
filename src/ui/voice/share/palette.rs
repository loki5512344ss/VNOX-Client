use crate::ui::slint::{MainWindow, ScreenShareWindow};
use slint::ComponentHandle;
pub(in crate::ui) fn sync_palette(main: &MainWindow, dialog: &ScreenShareWindow) {
    use crate::ui::slint::Theme;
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
}

#[cfg(all(target_os = "linux", feature = "screen-capture"))]
pub(in crate::ui) fn sync_viewer_palette(
    main: &ScreenShareWindow,
    dialog: &crate::ui::slint::ScreenViewerWindow,
) {
    use crate::ui::slint::Theme;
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
}
