//! A phone photo carries its rotation in its EXIF orientation; it must be drawn upright.

use dawsha_desktop::background_image::{load, Decoded};
use image::ImageEncoder;
use std::path::PathBuf;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "dawsha-background-orientation-{name}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("a temp folder");
    dir
}

/// A JPEG that is red on its left half and blue on its right half, as stored.
fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let mut rgb = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            rgb.extend(if x < width / 2 {
                [220, 20, 20]
            } else {
                [20, 20, 220]
            });
        }
    }
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 95)
        .write_image(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .expect("a jpeg");
    bytes
}

/// Puts an APP1 Exif segment with one orientation tag right after the JPEG start marker.
fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
    tiff.extend([0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1]);
    tiff.extend(orientation.to_be_bytes());
    tiff.extend([0, 0, 0, 0, 0, 0]);
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff);
    let length = u16::try_from(app1.len() + 2).expect("a short segment");
    let mut out = vec![0xff, 0xd8, 0xff, 0xe1];
    out.extend(length.to_be_bytes());
    out.extend(app1);
    out.extend(&jpeg[2..]);
    out
}

fn pixel(picture: &Decoded, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * picture.width + x) * 4) as usize;
    [picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2]]
}

#[test]
fn a_photo_with_orientation_six_is_turned_upright() {
    let dir = temp_dir("six");
    let path = dir.join("phone.jpg");
    std::fs::write(&path, with_orientation(&jpeg(16, 8), 6)).expect("a file");
    let picture = load(&path).expect("the photo loads");
    assert_eq!((picture.width, picture.height), (8, 16));
    let top = pixel(&picture, 4, 2);
    let bottom = pixel(&picture, 4, 13);
    assert!(top[0] > 150 && top[2] < 90, "top should be red: {top:?}");
    assert!(
        bottom[2] > 150 && bottom[0] < 90,
        "bottom should be blue: {bottom:?}"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_photo_without_orientation_keeps_its_stored_shape() {
    let dir = temp_dir("plain");
    let path = dir.join("plain.jpg");
    std::fs::write(&path, jpeg(16, 8)).expect("a file");
    let picture = load(&path).expect("the photo loads");
    assert_eq!((picture.width, picture.height), (16, 8));
    std::fs::remove_dir_all(&dir).ok();
}
