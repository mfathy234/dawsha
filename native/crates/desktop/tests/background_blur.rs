//! The blur: 0 to 20 px as Electron's slider, applied to the scaled picture on the worker, with a
//! radius that does not depend on how big the source picture was.

use dawsha_desktop::background_image::{
    blur_radius, blurred, Decoded, BLUR_DEFAULT, BLUR_MAX, BLUR_REFERENCE_WIDTH,
};

fn edge(width: u32, height: u32) -> Decoded {
    let mut rgba = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            let value = if x < width / 2 { 0 } else { 255 };
            rgba.extend([value, value, value, 255]);
        }
    }
    Decoded {
        width,
        height,
        rgba,
    }
}

fn grey(picture: &Decoded, x: u32, y: u32) -> u8 {
    picture.rgba[((y * picture.width + x) * 4) as usize]
}

#[test]
fn the_blur_range_and_default_are_electrons() {
    assert_eq!(BLUR_DEFAULT, 0);
    assert_eq!(BLUR_MAX, 20);
}

#[test]
fn the_radius_is_relative_to_the_reference_width() {
    assert_eq!(BLUR_REFERENCE_WIDTH, 1280);
    assert_eq!(blur_radius(0, 2560), 0.0);
    assert_eq!(blur_radius(10, 1280), 10.0);
    assert_eq!(blur_radius(10, 2560), 20.0);
}

#[test]
fn zero_blur_leaves_the_picture_as_it_is() {
    let picture = edge(64, 4);
    assert_eq!(blurred(picture.clone(), 0).expect("no blur"), picture);
}

#[test]
fn blur_softens_an_edge() {
    let sharp = edge(1280, 4);
    let soft = blurred(sharp, 10).expect("blurred");
    let mid = grey(&soft, 640, 2);
    assert!(mid > 40 && mid < 215, "the edge should be soft, got {mid}");
    assert!(grey(&soft, 100, 2) < 10 && grey(&soft, 1200, 2) > 245);
}

#[test]
fn the_look_does_not_depend_on_the_source_size() {
    let narrow = blurred(edge(1280, 4), 10).expect("blurred");
    let wide = blurred(edge(2560, 8), 10).expect("blurred");
    let narrow_at = grey(&narrow, 640 + 10, 2);
    let wide_at = grey(&wide, 1280 + 20, 4);
    assert!(
        narrow_at.abs_diff(wide_at) <= 12,
        "same look expected: {narrow_at} and {wide_at}"
    );
}
