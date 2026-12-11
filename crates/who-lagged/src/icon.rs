//! The tray icon's pixels: an anti-aliased filled circle, drawn at whatever size Windows asks for.

/// `n`×`n` BGRA pixels, straight (not premultiplied) alpha, as CreateIconIndirect expects.
pub fn icon_pixels(n: usize, (r, g, b): (u8, u8, u8)) -> Vec<u8> {
    let c = n as f32 / 2.0;
    let radius = c - n as f32 / 16.0; // a 1 px margin at 16 px
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let a = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if a > 0.0 {
                let i = (y * n + x) * 4;
                px[i..i + 4].copy_from_slice(&[b, g, r, (a * 255.0).round() as u8]);
            }
        }
    }
    px
}
