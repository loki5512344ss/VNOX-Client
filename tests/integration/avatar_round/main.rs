#[path = "../../../src/ui/avatar/round.rs"]
mod round;

mod geometry;

use slint::{Rgba8Pixel, SharedPixelBuffer};

fn solid(side: u32) -> slint::Image {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
    buffer
        .make_mut_slice()
        .fill(Rgba8Pixel::new(120, 130, 140, 255));
    round::circular_image(buffer)
}

#[test]
fn circle_leaves_a_transparent_margin_on_every_edge() {
    let pixels = solid(256).to_rgba8().expect("rounded pixels");
    let side = 256_usize;
    let at = |x: usize, y: usize| pixels.as_slice()[y * side + x];
    for index in 0..side {
        for (x, y) in [(index, 0), (index, side - 1), (0, index), (side - 1, index)] {
            assert_eq!(at(x, y).a, 0, "edge pixel ({x}, {y}) must be transparent");
        }
    }
    for (x, y) in [(1, 128), (254, 128), (128, 1), (128, 254)] {
        assert!(at(x, y).a < 255, "pixel ({x}, {y}) lies on the circle edge");
    }
    for (x, y) in [(2, 128), (253, 128), (128, 2), (128, 253)] {
        assert_eq!(at(x, y).a, 255, "pixel ({x}, {y}) is inside the circle");
    }
    assert_eq!(at(128, 128).a, 255);
    assert_eq!(at(128, 40).a, 255);
}

#[test]
fn circle_edge_is_antialiased_and_symmetric() {
    let pixels = solid(256).to_rgba8().expect("rounded pixels");
    let at = |x: usize, y: usize| pixels.as_slice()[y * 256 + x];
    assert!(pixels.as_slice().iter().any(|p| p.a > 0 && p.a < 255));
    for y in 0..256 {
        for x in 0..256 {
            assert_eq!(at(x, y).a, at(255 - x, y).a);
            assert_eq!(at(x, y).a, at(x, 255 - y).a);
        }
    }
}

#[test]
fn shrinking_keeps_a_smooth_symmetric_edge() {
    for side in [20_u32, 40, 110, 240] {
        let pixels = round::fit_image(solid(256), side.cast_signed())
            .to_rgba8()
            .expect("resampled pixels");
        assert_eq!((pixels.width(), pixels.height()), (side, side));
        let side = side as usize;
        let at = |x: usize, y: usize| pixels.as_slice()[y * side + x];
        let partial = pixels
            .as_slice()
            .iter()
            .filter(|pixel| pixel.a > 15 && pixel.a < 240)
            .count();
        assert!(
            partial >= side,
            "{side}px edge has only {partial} soft pixels"
        );
        for y in 0..side {
            for x in 0..side {
                assert!(at(x, y).a.abs_diff(at(side - 1 - x, y).a) <= 1);
                assert!(at(x, y).a.abs_diff(at(x, side - 1 - y).a) <= 1);
            }
        }
        // Averaging with the transparent surroundings must not darken the picture.
        let edge = pixels.as_slice().iter().filter(|pixel| pixel.a > 0);
        for pixel in edge {
            assert!(pixel.g.abs_diff(130) <= 2);
        }
    }
}
