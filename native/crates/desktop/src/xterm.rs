//! Standard xterm 256-colour table implementation.

/// Returns the colour from the xterm 256-colour cube or grey ramp.
///
/// - Indexes 0..=15 are not handled here (they come from the app's theme).
/// - Indexes 16..=231 represent a 6x6x6 colour cube.
/// - Indexes 232..=255 represent a grey ramp.
pub fn cube_or_grey(index: u8) -> Option<(u8, u8, u8)> {
    if (16..=231).contains(&index) {
        let i = index - 16;
        let r_idx = usize::from(i / 36);
        let g_idx = usize::from((i / 6) % 6);
        let b_idx = usize::from(i % 6);

        const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

        let r = *LEVELS.get(r_idx)?;
        let g = *LEVELS.get(g_idx)?;
        let b = *LEVELS.get(b_idx)?;
        return Some((r, g, b));
    }

    if (232..=255).contains(&index) {
        let v = 8 + 10 * (index - 232);
        return Some((v, v, v));
    }

    None
}

/// Returns the standard ANSI 16-colour palette.
///
/// - Indexes 0..=15 are returned based on the `dark` theme flag.
/// - Indexes > 15 return `None`.
pub fn ansi16(index: u8, dark: bool) -> Option<(u8, u8, u8)> {
    if index > 15 {
        return None;
    }

    const DARK_COLORS: [(u8, u8, u8); 16] = [
        (0x1d, 0x21, 0x28),
        (0xff, 0x7b, 0x7b),
        (0x4a, 0xde, 0x9f),
        (0xf5, 0xb5, 0x4a),
        (0x72, 0xb4, 0xff),
        (0xc0, 0x8c, 0xff),
        (0x4c, 0xd4, 0xd4),
        (0xd9, 0xde, 0xe8),
        (0x5a, 0x64, 0x76),
        (0xff, 0x9e, 0x9e),
        (0x7a, 0xf0, 0xb8),
        (0xff, 0xd0, 0x7a),
        (0x9c, 0xcb, 0xff),
        (0xd6, 0xb3, 0xff),
        (0x7a, 0xe6, 0xe6),
        (0xff, 0xff, 0xff),
    ];

    const LIGHT_COLORS: [(u8, u8, u8); 16] = [
        (0x1d, 0x24, 0x30),
        (0xb3, 0x26, 0x1e),
        (0x0b, 0x7a, 0x52),
        (0x8a, 0x53, 0x00),
        (0x1f, 0x5f, 0xbf),
        (0x7a, 0x3d, 0xc4),
        (0x0a, 0x73, 0x7a),
        (0x56, 0x61, 0x74),
        (0x8a, 0x93, 0xa3),
        (0xd0, 0x3b, 0x32),
        (0x12, 0x99, 0x68),
        (0xa8, 0x6a, 0x00),
        (0x2f, 0x74, 0xd9),
        (0x92, 0x55, 0xdb),
        (0x10, 0x8c, 0x94),
        (0x14, 0x1a, 0x22),
    ];

    let palette = if dark { &DARK_COLORS } else { &LIGHT_COLORS };
    palette.get(usize::from(index)).copied()
}
