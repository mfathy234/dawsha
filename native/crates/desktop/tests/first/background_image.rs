//! The background picture: the real type from the first bytes, size and pixel limits, scaling to
//! what a screen shows, and the dim steps Dawsha 1 uses.

use dawsha_desktop::background_image::{check_pixels, check_size, load, MAX_FILE_BYTES};
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("dawsha-background-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    dir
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
