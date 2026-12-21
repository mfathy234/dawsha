//! Dawsha's app icon (the same artwork as the Electron app) for the window title bar and the tray.

const ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// The icon as RGBA pixels with its width and height, decoded from the bundled PNG.
pub fn rgba() -> Option<(Vec<u8>, u32, u32)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    pixels.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => pixels,
        png::ColorType::GrayscaleAlpha => pixels
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[gray, alpha]| [gray, gray, gray, alpha])
            .collect(),
        _ => return None,
    };
    Some((rgba, info.width, info.height))
}

/// The window icon, or None when the bundled image cannot be read.
pub fn window_icon() -> Option<iced::window::Icon> {
    let (pixels, width, height) = rgba()?;
    iced::window::icon::from_rgba(pixels, width, height).ok()
}
