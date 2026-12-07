//! Deterministic colors for local participant tiles.
pub fn dominant_color(rgba: &[[u8; 4]], fallback: [u8; 3]) -> [u8; 3] {
    // Quantized histogram groups nearby shades; alpha weights ignore invisible padding.
    // Ordered buckets and a strict comparison resolve equal weights consistently.
    let mut buckets = [[0u64; 4]; 512];
    for &[r, g, b, a] in rgba {
        let index = (usize::from(r >> 5) << 6) | (usize::from(g >> 5) << 3) | usize::from(b >> 5);
        let bucket = &mut buckets[index];
        bucket[0] += u64::from(a);
        bucket[1] += u64::from(r) * u64::from(a);
        bucket[2] += u64::from(g) * u64::from(a);
        bucket[3] += u64::from(b) * u64::from(a);
    }
    let mut winner = [0u64; 4];
    for bucket in buckets {
        if bucket[0] > winner[0] {
            winner = bucket;
        }
    }
    if winner[0] == 0 {
        fallback
    } else {
        std::array::from_fn(|index| (winner[index + 1] / winner[0]) as u8)
    }
}
pub fn tile_color(seed: [u8; 3], light: bool) -> [u8; 3] {
    // Bound every channel, including extreme input colors. This keeps primary text
    // above WCAG 4.5:1 in both built-in theme families while preserving avatar hue.
    seed.map(|channel| {
        if light {
            (190 + u16::from(channel) / 5) as u8
        } else {
            (22 + u16::from(channel) / 5) as u8
        }
    })
}
pub fn initials_color(name: &str) -> [u8; 3] {
    let hash = name.bytes().fold(2_166_136_261u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    // The fallback circle uses white initials in both themes.
    [0, 8, 16].map(|shift| 48 + ((hash >> shift) & 63) as u8)
}
