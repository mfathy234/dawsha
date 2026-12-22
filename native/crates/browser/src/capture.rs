//! Captures a selected page rectangle through the operating system's screen API.

use crate::CaptureRegion;
use image::ImageFormat;
use screenshots::Screen;
use std::io::Cursor;

/// Captures one display region and encodes it as PNG data.
pub(super) fn capture_region(region: CaptureRegion) -> Result<Vec<u8>, String> {
    if region.width == 0 || region.height == 0 || region.width > 10_000 || region.height > 10_000 {
        return Err("The selected page area is outside the visible screen.".to_string());
    }
    let screen = Screen::from_point(region.x, region.y).map_err(|error| {
        format!("Could not find the screen under the selected element: {error}")
    })?;
    let local_x = region.x - screen.display_info.x;
    let local_y = region.y - screen.display_info.y;
    let image = screen
        .capture_area(local_x, local_y, region.width, region.height)
        .map_err(|error| format!("Could not capture the selected page element: {error}"))?;
    let mut encoded = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut encoded, ImageFormat::Png)
        .map_err(|error| format!("Could not encode the selected page screenshot: {error}"))?;
    Ok(encoded.into_inner())
}
