//! The background picture behind the session panes: its real type from the first bytes, its size
//! limits, decoding (run off the window thread by the caller) and scaling to what a screen shows.

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::io::Cursor;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

static DECODES: AtomicUsize = AtomicUsize::new(0);

/// The largest picture file that is kept, in bytes.
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// The most pixels a picture may have before it is decoded.
pub const MAX_PIXELS: u64 = 36_000_000;
/// The longest side a kept picture is scaled to. A 4K screen is 3840 wide; the grid stretches
/// this copy to the window, so a larger copy would only use memory.
pub const MAX_SIDE: u32 = 2560;
/// The dim a new picture starts with, in percent. Dawsha 1 starts at 60; Dawsha starts at 70
/// because with 60 the Daylight Dark theme (dark terminal on a light surface) reads at 3.57:1 over
/// a white picture, and 68 is the lowest dim that reaches 4.5:1 there. A dim the person chose is
/// kept as it is, even below this.
pub const DIM_DEFAULT: u8 = 70;
/// The most a picture is dimmed, in percent: Dawsha 1's slider stops here.
pub const DIM_MAX: u8 = 90;
/// The blur Dawsha 1 starts with, in pixels.
pub const BLUR_DEFAULT: u8 = 0;
/// The most a picture is blurred, in pixels: Dawsha 1's slider stops here.
pub const BLUR_MAX: u8 = 20;
/// The window width the blur radius is measured on, in pixels.
pub const BLUR_REFERENCE_WIDTH: u32 = 1280;
/// The extensions the picker offers, as Dawsha 1's picker does.
pub const PICKABLE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];

const MAX_DECODE_SIDE: u32 = 16_384;
const MAX_DECODE_ALLOC: u64 = 512 * 1024 * 1024;
const READ_FAILED: &str = "That file could not be read.";
const EMPTY_FILE: &str = "That file is empty or not an image.";
const TYPE_FAILED: &str = "Use a PNG, JPG, WebP, GIF or BMP image.";

/// The picture types that are accepted, found from the file's first bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    Webp,
    Bmp,
}

/// A decoded picture: its size in pixels and its RGBA bytes, already scaled for the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The type of a picture from its first bytes, or None when they are not a picture type.
pub fn kind_of(bytes: &[u8]) -> Option<ImageKind> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageKind::Png)
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageKind::Jpeg)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageKind::Gif)
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        Some(ImageKind::Webp)
    } else if bytes.starts_with(b"BM") {
        Some(ImageKind::Bmp)
    } else {
        None
    }
}

/// Refuses a file over [`MAX_FILE_BYTES`].
pub fn check_size(bytes: u64) -> Result<(), String> {
    if bytes > MAX_FILE_BYTES {
        return Err("That image is over 20 MB.".into());
    }
    Ok(())
}

/// Refuses a picture with more than [`MAX_PIXELS`] pixels, before it is decoded.
pub fn check_pixels(width: u32, height: u32) -> Result<(), String> {
    if u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("That image is too large. Use one under 36 megapixels.".into());
    }
    Ok(())
}

/// The size a picture is drawn at so that its longest side is at most `max_side`, keeping its shape.
pub fn fit_size(width: u32, height: u32, max_side: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= max_side || longest == 0 {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled =
            (u64::from(side) * u64::from(max_side) + u64::from(longest) / 2) / u64::from(longest);
        u32::try_from(scaled.max(1)).unwrap_or(max_side)
    };
    (scale(width), scale(height))
}

/// The dim in percent, kept between 0 and [`DIM_MAX`].
pub fn clamp_dim(dim: u8) -> u8 {
    dim.min(DIM_MAX)
}

/// The opacity of the dim layer over the picture, from 0 to 1.
pub fn dim_alpha(dim: u8) -> f32 {
    f32::from(clamp_dim(dim)) / 100.0
}

/// Reads, checks and decodes a picture file. Call it off the window thread: it reads the file and
/// decodes it. The result is scaled to at most [`MAX_SIDE`] on its longest side.
pub fn load(path: &Path) -> Result<Decoded, String> {
    DECODES.fetch_add(1, Ordering::SeqCst);
    let meta = std::fs::metadata(path).map_err(|_| READ_FAILED.to_string())?;
    if !meta.is_file() {
        return Err(READ_FAILED.into());
    }
    if meta.len() == 0 {
        return Err(EMPTY_FILE.into());
    }
    check_size(meta.len())?;
    let bytes = std::fs::read(path).map_err(|_| READ_FAILED.to_string())?;
    check_size(u64::try_from(bytes.len()).unwrap_or(u64::MAX))?;
    if kind_of(&bytes).is_none() {
        return Err(TYPE_FAILED.into());
    }
    decode(&bytes)
}

/// How many times a picture file has been read for display in this process; a frame never adds one.
pub fn decodes_started() -> usize {
    DECODES.load(Ordering::SeqCst)
}

fn decode(bytes: &[u8]) -> Result<Decoded, String> {
    let (width, height) = reader(bytes)?
        .into_dimensions()
        .map_err(|_| READ_FAILED.to_string())?;
    check_pixels(width, height)?;
    let mut reader = reader(bytes)?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().map_err(|_| READ_FAILED.to_string())?;
    let orientation = decoder.orientation().map_err(|_| READ_FAILED.to_string())?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| READ_FAILED.to_string())?;
    image.apply_orientation(orientation);
    let rgba = scale(image).to_rgba8();
    Ok(Decoded {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

/// The blur radius in pixels for a picture `width` pixels wide. The slider's value is the radius
/// on a window [`BLUR_REFERENCE_WIDTH`] pixels wide, so a larger picture is blurred by more pixels
/// and looks the same on screen.
pub fn blur_radius(blur: u8, width: u32) -> f32 {
    f32::from(blur.min(BLUR_MAX)) * width as f32 / BLUR_REFERENCE_WIDTH as f32
}

/// Blurs a decoded picture by the slider's value; a zero value returns it unchanged.
pub fn blurred(decoded: Decoded, blur: u8) -> Result<Decoded, String> {
    let radius = blur_radius(blur, decoded.width);
    if radius <= 0.0 {
        return Ok(decoded);
    }
    let (width, height) = (decoded.width, decoded.height);
    let picture = image::RgbaImage::from_raw(width, height, decoded.rgba)
        .ok_or_else(|| READ_FAILED.to_string())?;
    let rgba = image::imageops::fast_blur(&picture, radius);
    Ok(Decoded {
        width,
        height,
        rgba: rgba.into_raw(),
    })
}

/// [`load`] followed by [`blurred`]: what the window draws for a saved picture and blur.
pub fn load_blurred(path: &Path, blur: u8) -> Result<Decoded, String> {
    blurred(load(path)?, blur)
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, String> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| READ_FAILED.to_string())
}

fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    limits
}

fn scale(image: DynamicImage) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    let (fitted_width, fitted_height) = fit_size(width, height, MAX_SIDE);
    if (fitted_width, fitted_height) == (width, height) {
        image
    } else {
        image.resize_exact(fitted_width, fitted_height, FilterType::Triangle)
    }
}
