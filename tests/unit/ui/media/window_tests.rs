use super::{ComponentHandle, ScreenShareWindow};

use slint::platform::{
    Platform, PlatformError, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use slint::{PhysicalSize, Rgb8Pixel, SharedPixelBuffer};
use std::{cell::RefCell, rc::Rc};
struct PlatformAdapter(Rc<RefCell<Vec<Rc<MinimalSoftwareWindow>>>>);
impl Platform for PlatformAdapter {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        self.0.borrow_mut().push(surface.clone());
        Ok(surface)
    }
}
fn render(
    window: &impl ComponentHandle,
    surface: &MinimalSoftwareWindow,
    name: &str,
    width: u32,
    height: u32,
) {
    surface.set_size(PhysicalSize::new(width, height));
    window.window().request_redraw();
    let mut pixels = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    assert!(surface.draw_if_needed(|renderer| {
        renderer.render(pixels.make_mut_slice(), width as usize);
    }));
    assert!(
        pixels.as_bytes().windows(3).any(|pair| pair[0] != pair[1]),
        "rendered content"
    );
    if let Some(path) = std::env::var_os("VNOX_UI_SNAPSHOT_DIR") {
        std::fs::create_dir_all(&path).expect("snapshot dir");
        image::save_buffer(
            std::path::PathBuf::from(path).join(format!("{name}.png")),
            pixels.as_bytes(),
            width,
            height,
            image::ColorType::Rgb8,
        )
        .expect("rendered PNG");
    }
}
#[test]
fn broadcast_windows_render_without_opening_capture_or_audio_devices() {
    let surfaces = Rc::new(RefCell::new(Vec::new()));
    slint::platform::set_platform(Box::new(PlatformAdapter(surfaces.clone())))
        .expect("software platform");
    let preview = ScreenShareWindow::new().expect("preview window");
    preview.set_capable(true);
    preview.set_can_broadcast(true);
    preview.show().expect("show preview");
    assert!(!preview.get_running() && !preview.get_publishing());
    render(&preview, &surfaces.borrow()[0], "screen-preview", 820, 810);
    preview.hide().expect("hide preview");
    let viewer = crate::ui::slint::ScreenViewerWindow::new().expect("viewer window");
    viewer.set_publisher("Synthetic test publisher".into());
    viewer.show().expect("show viewer");
    assert!(!viewer.get_has_frame());
    render(&viewer, &surfaces.borrow()[1], "screen-viewer", 1100, 720);
    viewer.hide().expect("hide viewer");
}
