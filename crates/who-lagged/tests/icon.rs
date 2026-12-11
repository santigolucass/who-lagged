use who_lagged::icon::icon_pixels;

#[test]
fn icon_is_drawn_at_the_requested_size() {
    for n in [16, 20, 24, 32] {
        assert_eq!(icon_pixels(n, (10, 20, 30)).len(), n * n * 4, "size {n}");
    }
}

/// Icons made with CreateIconIndirect take straight (not premultiplied) alpha: the colour of a
/// half-covered edge pixel stays the full colour, only its alpha drops.
#[test]
fn edge_pixels_keep_full_colour_with_partial_alpha() {
    let n = 32;
    let px = icon_pixels(n, (0x2E, 0xB8, 0x72));
    let at = |x: usize, y: usize| &px[(y * n + x) * 4..(y * n + x) * 4 + 4];
    assert_eq!(at(n / 2, n / 2), [0x72, 0xB8, 0x2E, 255]); // BGRA, centre fully opaque
    assert_eq!(at(0, 0)[3], 0); // corner transparent
    let edge = (0..n).map(|x| at(x, n / 2)).find(|p| p[3] > 0 && p[3] < 255).expect("an anti-aliased edge");
    assert_eq!(&edge[..3], &[0x72, 0xB8, 0x2E]);
}
