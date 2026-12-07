use super::avatar_color;

#[test]
fn narrow_repeated_columns_cannot_override_the_majority_of_an_avatar() {
    let mut pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(512, 512);
    for (index, pixel) in pixels.make_mut_slice().iter_mut().enumerate() {
        *pixel = if index % 64 == 0 {
            slint::Rgba8Pixel::new(20, 40, 200, 255)
        } else {
            slint::Rgba8Pixel::new(200, 40, 20, 255)
        };
    }
    assert_eq!(
        avatar_color(&slint::Image::from_rgba8(pixels), [0; 3]),
        [200, 40, 20]
    );
}

#[test]
fn transparent_avatar_uses_the_current_fallback_after_a_name_change() {
    let pixels = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(4, 4);
    let image = slint::Image::from_rgba8(pixels);
    assert_eq!(avatar_color(&image, [50, 60, 70]), [50, 60, 70]);
    assert_eq!(avatar_color(&image, [80, 90, 100]), [80, 90, 100]);
}
