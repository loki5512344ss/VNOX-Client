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
    let center = f64::from(side) / 2.0;
    // Keep a transparent margin so rounding the displayed size never cuts into visible pixels.
    let radius = center - 1.5;
    for (index, pixel) in result.make_mut_slice().iter_mut().enumerate() {
        let x = index % side as usize;
        let y = index / side as usize;
        *pixel =
            source.as_slice()[(y + top as usize) * source.width() as usize + x + left as usize];
        let distance =
            ((x as f64 + 0.5 - center).powi(2) + (y as f64 + 0.5 - center).powi(2)).sqrt();
        if distance < radius - 1.0 {
            continue;
        }
        let mut covered = 0_u32;
        if distance < radius + 1.0 {
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = x as f64 + (f64::from(sx) + 0.5) / 4.0 - center;
                    let dy = y as f64 + (f64::from(sy) + 0.5) / 4.0 - center;
                    covered += u32::from(dx * dx + dy * dy <= radius * radius);
                }
            }
        }
        pixel.a = ((u32::from(pixel.a) * covered + 8) / 16) as u8;
    }
    Image::from_rgba8(result)
}

/// Resample an avatar to the number of device pixels it is shown at.
///
/// Renderers pick single source pixels when they shrink a picture, which turns the
/// baked circle edge into steps. A picture of the displayed size keeps it smooth.
pub fn fit_image(source: Image, side: i32) -> Image {
    let Ok(side @ 1..=1024) = u32::try_from(side) else {
        return source;
    };
    let Some(pixels) = source.to_rgba8() else {
        return source;
    };
    let edge = pixels.width().min(pixels.height());
    if edge == 0 || (pixels.width() == side && pixels.height() == side) {
        return source;
    }
    let stride = pixels.width() as usize;
    let left = ((pixels.width() - edge) / 2) as usize;
    let top = ((pixels.height() - edge) / 2) as usize;
    let spans = spans(edge, side);
    let mut result = SharedPixelBuffer::<Rgba8Pixel>::new(side, side);
    for (index, pixel) in result.make_mut_slice().iter_mut().enumerate() {
        let (first_x, columns) = &spans[index % side as usize];
        let (first_y, rows) = &spans[index / side as usize];
        // Colors are averaged premultiplied so transparent pixels do not bleed in.
        let mut sum = [0.0_f64; 4];
        for (dy, row_weight) in rows.iter().enumerate() {
            let start = (top + first_y + dy) * stride + left + first_x;
            for (dx, column_weight) in columns.iter().enumerate() {
                let from = pixels.as_slice()[start + dx];
                let alpha = f64::from(from.a) * row_weight * column_weight;
                sum[0] += f64::from(from.r) * alpha;
                sum[1] += f64::from(from.g) * alpha;
                sum[2] += f64::from(from.b) * alpha;
                sum[3] += alpha;
            }
        }
        let channel = |value: f64| (value / sum[3].max(f64::EPSILON)).round() as u8;
        *pixel = Rgba8Pixel::new(
            channel(sum[0]),
            channel(sum[1]),
            channel(sum[2]),
            sum[3].round() as u8,
        );
    }
    Image::from_rgba8(result)
}

/// For every target pixel: the first source pixel it covers and the share of each one.
/// Shrinking averages the whole covered area; enlarging interpolates between neighbors.
fn spans(source: u32, target: u32) -> Vec<(usize, Vec<f64>)> {
    let step = f64::from(source) / f64::from(target);
    let width = step.max(1.0);
    (0..target)
        .map(|index| {
            let center = (f64::from(index) + 0.5) * step;
            let from = (center - width / 2.0).max(0.0);
            let to = (center + width / 2.0).min(f64::from(source));
            let first = from.floor() as usize;
            let weights = (first..to.ceil() as usize)
                .map(|at| (to.min(at as f64 + 1.0) - from.max(at as f64)) / (to - from))
                .collect();
            (first, weights)
        })
        .collect()
}
