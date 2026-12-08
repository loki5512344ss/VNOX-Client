use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Center-crop an avatar and bake an antialiased circle into its alpha channel.
/// The resulting image can be composited over any surface without painted masks.
pub fn circular_image(source: SharedPixelBuffer<Rgba8Pixel>) -> Image {
    let side = source.width().min(source.height());
    if side == 0 {
        return Image::default();
    }
    let left = (source.width() - side) / 2;
    let top = (source.height() - side) / 2;
    let mut result = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
    let radius = f64::from(side) / 2.0;
    for (index, pixel) in result.make_mut_slice().iter_mut().enumerate() {
        let x = index % side as usize;
        let y = index / side as usize;
        *pixel =
            source.as_slice()[(y + top as usize) * source.width() as usize + x + left as usize];
        let distance =
            ((x as f64 + 0.5 - radius).powi(2) + (y as f64 + 0.5 - radius).powi(2)).sqrt();
        if distance < radius - 1.0 {
            continue;
        }
        let mut covered = 0_u32;
        if distance < radius + 1.0 {
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = x as f64 + (f64::from(sx) + 0.5) / 4.0 - radius;
                    let dy = y as f64 + (f64::from(sy) + 0.5) / 4.0 - radius;
                    covered += u32::from(dx * dx + dy * dy <= radius * radius);
                }
            }
        }
        pixel.a = ((u32::from(pixel.a) * covered + 8) / 16) as u8;
    }
    Image::from_rgba8(result)
}
