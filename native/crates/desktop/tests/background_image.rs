//! The background picture: the real type from the first bytes, size and pixel limits, scaling to
//! what a screen shows, and the dim steps Electron uses.

use dawsha_desktop::background_image::{
    check_pixels, check_size, clamp_dim, dim_alpha, fit_size, kind_of, load, ImageKind,
    DIM_DEFAULT, DIM_MAX, MAX_FILE_BYTES, MAX_SIDE,
};
use image::{Rgba, RgbaImage};
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-background-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    dir
}

fn write_png(path: &Path, width: u32, height: u32) {
    RgbaImage::from_pixel(width, height, Rgba([10, 20, 30, 255]))
        .save_with_format(path, image::ImageFormat::Png)
        .expect("a png file");
}

#[test]
fn the_type_comes_from_the_first_bytes_not_the_name() {
    assert_eq!(kind_of(b"\x89PNG\r\n\x1a\nrest"), Some(ImageKind::Png));
    assert_eq!(kind_of(b"\xff\xd8\xffdata"), Some(ImageKind::Jpeg));
    assert_eq!(kind_of(b"GIF89a....."), Some(ImageKind::Gif));
    assert_eq!(kind_of(b"GIF87a....."), Some(ImageKind::Gif));
    assert_eq!(kind_of(b"RIFF\x10\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
    assert_eq!(kind_of(b"BM\x36\0\0\0"), Some(ImageKind::Bmp));
    assert_eq!(kind_of(b"RIFF\x10\0\0\0WAVEfmt "), None);
    assert_eq!(kind_of(b"plain text, not a picture"), None);
    assert_eq!(kind_of(b""), None);
}

#[test]
fn a_png_saved_under_a_jpg_name_still_loads() {
    let dir = temp_dir("name");
    let path = dir.join("picture.jpg");
    write_png(&path, 4, 3);
    let loaded = load(&path).expect("the picture loads");
    assert_eq!((loaded.width, loaded.height), (4, 3));
    assert_eq!(loaded.rgba.len(), 4 * 3 * 4);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_text_file_is_refused_whatever_its_name() {
    let dir = temp_dir("text");
    let path = dir.join("notes.png");
    std::fs::write(&path, "this is not a picture").expect("a file");
    assert_eq!(
        load(&path).err().as_deref(),
        Some("Use a PNG, JPG, WebP, GIF or BMP image.")
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_empty_or_missing_file_gets_the_plain_message() {
    let dir = temp_dir("empty");
    let empty = dir.join("empty.png");
    std::fs::write(&empty, b"").expect("a file");
    assert_eq!(
        load(&empty).err().as_deref(),
        Some("That file is empty or not an image.")
    );
    assert_eq!(
        load(&dir.join("gone.png")).err().as_deref(),
        Some("That file could not be read.")
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_file_over_the_byte_limit_is_refused_without_reading_it() {
    assert!(check_size(MAX_FILE_BYTES).is_ok());
    assert_eq!(
        check_size(MAX_FILE_BYTES + 1).err().as_deref(),
        Some("That image is over 20 MB.")
    );
}

#[test]
fn a_picture_over_the_pixel_limit_is_refused() {
    assert!(check_pixels(3840, 2160).is_ok());
    assert!(check_pixels(7680, 4320).is_ok());
    assert_eq!(
        check_pixels(9000, 9000).err().as_deref(),
        Some("That image is too large. Use one under 36 megapixels.")
    );
}

#[test]
fn scaling_keeps_the_shape_and_fits_the_screen_limit() {
    assert_eq!(MAX_SIDE, 2560);
    assert_eq!(fit_size(3840, 2160, MAX_SIDE), (2560, 1440));
    assert_eq!(fit_size(800, 600, MAX_SIDE), (800, 600));
    assert_eq!(fit_size(5000, 1000, MAX_SIDE), (2560, 512));
    assert_eq!(fit_size(1, 5000, MAX_SIDE), (1, 2560));
}

#[test]
fn a_4k_picture_is_scaled_down_before_it_is_kept() {
    let dir = temp_dir("4k");
    let path = dir.join("wall.png");
    write_png(&path, 3840, 2160);
    let loaded = load(&path).expect("the 4K picture loads");
    assert_eq!((loaded.width, loaded.height), (2560, 1440));
    assert_eq!(loaded.rgba.len(), 2560 * 1440 * 4);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_dim_steps_match_electron() {
    assert_eq!(DIM_DEFAULT, 70);
    assert_eq!(DIM_MAX, 90);
    assert_eq!(clamp_dim(0), 0);
    assert_eq!(clamp_dim(95), 90);
    assert!((dim_alpha(70) - 0.7).abs() < f32::EPSILON);
    assert!((dim_alpha(0) - 0.0).abs() < f32::EPSILON);
}
