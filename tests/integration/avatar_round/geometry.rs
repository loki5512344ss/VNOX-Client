//! Renders the real `AvatarView` with the software renderer and measures its pixels.
use std::rc::Rc;

use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, PhysicalSize, Rgba8Pixel, SharedPixelBuffer};

#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::todo,
    reason = "Slint generated code contains internal unwrap, panic, and todo calls."
)]
mod stage {
    slint::slint! {
        #[edition = "1.19"]
        import { AvatarView } from "../../../src/ui/slint/common/avatar/avatar-view.slint";
        import { Theme } from "../../../src/ui/slint/common/theme/theme.slint";
        export { Theme }
        export component AvatarStage inherits Window {
            in property <length> side;
            in property <image> portrait;
            in property <bool> speaking;
            background: black;
            AvatarView {
                x: 24px; y: 24px; width: root.side; height: root.side;
                source: root.portrait; has-source: true; speaking: root.speaking;
            }
        }
    }
}

const CANVAS: u32 = 400;

struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

/// Total weight and weighted center of the pixels picked by `weight`.
fn measure(
    pixels: &[PremultipliedRgbaColor],
    weight: impl Fn(&PremultipliedRgbaColor) -> u8,
) -> (f64, [f64; 2]) {
    let mut total = 0.0;
    let mut sum = [0.0, 0.0];
    for (index, pixel) in (0_u32..).zip(pixels) {
        let value = f64::from(weight(pixel)) / 255.0;
        total += value;
        sum[0] += value * f64::from(index % CANVAS);
        sum[1] += value * f64::from(index / CANVAS);
    }
    (total, [sum[0] / total, sum[1] / total])
}

#[test]
fn picture_and_speaking_ring_share_a_center_with_a_smooth_edge() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).expect("headless platform");
    let stage = stage::AvatarStage::new().expect("avatar stage");
    stage
        .global::<stage::Theme>()
        .on_fit_avatar(crate::round::fit_image);
    let mut source = SharedPixelBuffer::<Rgba8Pixel>::new(256, 256);
    source
        .make_mut_slice()
        .fill(Rgba8Pixel::new(0, 0, 255, 255));
    stage.set_portrait(crate::round::circular_image(source));
    stage.show().expect("show stage");

    // The picture is pure blue; the ring is green, so its blue never exceeds its green.
    let blue = |pixel: &PremultipliedRgbaColor| pixel.blue.saturating_sub(pixel.green);
    for scale in [1.0_f32, 1.25, 2.0] {
        window.dispatch_event(WindowEvent::ScaleFactorChanged {
            scale_factor: scale,
        });
        window.set_size(PhysicalSize::new(CANVAS, CANVAS));
        for side in [20.0_f32, 32.0, 56.0, 120.0] {
            let render = |speaking: bool| {
                stage.set_side(side);
                stage.set_speaking(speaking);
                window.request_redraw();
                let mut pixels =
                    vec![PremultipliedRgbaColor::default(); (CANVAS * CANVAS) as usize];
                window.draw_if_needed(|renderer| {
                    renderer.render(&mut pixels, CANVAS as usize);
                });
                pixels
            };
            let label = format!("{side}px at scale {scale}");
            let width = f64::from((side * scale).round());

            let quiet = render(false);
            let soft = quiet
                .iter()
                .filter(|pixel| (16..240).contains(&blue(pixel)))
                .count();
            assert!(
                f64::from(u32::try_from(soft).unwrap_or(0)) >= width,
                "{label}: {soft} soft"
            );
            let (full_area, _) = measure(&quiet, blue);

            let speaking = render(true);
            let (area, picture) = measure(&speaking, blue);
            let (ring_area, ring) = measure(&speaking, |pixel| pixel.green);
            assert!(ring_area > width, "{label}: ring is missing");
            let offset = (picture[0] - ring[0]).hypot(picture[1] - ring[1]);
            assert!(offset < 0.3, "{label}: centers differ by {offset:.2}px");
            if side < 40.0 {
                assert!(
                    area > full_area * 0.97,
                    "{label}: the ring eats the picture"
                );
            }
        }
    }
}
