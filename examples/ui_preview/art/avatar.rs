//! Repeatable, disk-free abstract portraits seeded by the participant's name.
use super::round;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

/// Stored at 256 px so any displayed size only downsamples and keeps a smooth edge.
const SIDE: u32 = 256;
/// Portrait geometry is authored on a 96-unit grid.
const UNIT: f64 = 96.0 / SIDE as f64;

pub fn avatar(name: &str) -> Image {
    let seed = name.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    let colors: [[u8; 3]; 6] = [
        [56, 123, 171],
        [176, 91, 100],
        [109, 143, 72],
        [126, 92, 174],
        [191, 133, 62],
        [57, 149, 141],
    ];
    let base = colors[seed as usize % colors.len()];
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(SIDE, SIDE);
    for (index, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        const SAMPLES: u32 = 4;
        let mut coverage = [0_u32; 3];
        for sy in 0..SAMPLES {
            for sx in 0..SAMPLES {
                let x = ((index % SIDE as usize) as f64
                    + (f64::from(sx) + 0.5) / f64::from(SAMPLES))
                    * UNIT;
                let y = ((index / SIDE as usize) as f64
                    + (f64::from(sy) + 0.5) / f64::from(SAMPLES))
                    * UNIT;
                let head = (x - 48.0).powi(2) + (y - 37.0).powi(2) < 18_f64.powi(2);
                let shoulders = (x - 48.0).powi(2) * 2.0 + (y - 92.0).powi(2) < 37_f64.powi(2);
                let hair = head && y < 30.0 + f64::from(seed % 9);
                let eye = (36.0..40.0).contains(&y)
                    && ((40.0..44.0).contains(&x) || (53.0..57.0).contains(&x));
                let sample = if hair || eye {
                    [38, 33, 46]
                } else if head {
                    [237, 192, 154]
                } else if shoulders {
                    base.map(|channel| channel / 2)
                } else {
                    base
                };
                for channel in 0..3 {
                    coverage[channel] += u32::from(sample[channel]);
                }
            }
        }
        let rgb = coverage.map(|value| (value / (SAMPLES * SAMPLES)) as u8);
        *pixel = Rgba8Pixel::new(rgb[0], rgb[1], rgb[2], 255);
    }
    round::circular_image(buffer)
}
