//! Repeatable, disk-free abstract portraits seeded by the participant's name.
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

pub fn avatar(name: &str) -> Image {
    let seed = name.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    let colors = [
        [56, 123, 171],
        [176, 91, 100],
        [109, 143, 72],
        [126, 92, 174],
        [191, 133, 62],
        [57, 149, 141],
    ];
    let base = colors[seed as usize % colors.len()];
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(96, 96);
    for (index, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let x = i32::try_from(index % 96).unwrap_or_default();
        let y = i32::try_from(index / 96).unwrap_or_default();
        let head = (x - 48).pow(2) + (y - 37).pow(2) < 18_i32.pow(2);
        let shoulders = (x - 48).pow(2) * 2 + (y - 92).pow(2) < 37_i32.pow(2);
        let hair = head && y < 30 + i32::try_from(seed % 9).unwrap_or_default();
        let eye = (36..=39).contains(&y) && ((40..=43).contains(&x) || (53..=56).contains(&x));
        let rgb = if hair || eye {
            [38, 33, 46]
        } else if head {
            [237, 192, 154]
        } else if shoulders {
            base.map(|channel| channel / 2)
        } else {
            base
        };
        *pixel = Rgba8Pixel::new(rgb[0], rgb[1], rgb[2], 255);
    }
    Image::from_rgba8(buffer)
}
