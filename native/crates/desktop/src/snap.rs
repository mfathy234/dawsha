//! Window pictures and their system-wide shortcut.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PICTURE: AtomicU64 = AtomicU64::new(1);
/// Default shortcut for a window picture.
pub const DEFAULT_SHORTCUT: &str = "Ctrl+Alt+S";
const MAX_SIDE: u32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub modifiers: u32,
    pub key: u32,
}

/// Parses the shortcut shown in Settings.
pub fn parse_shortcut(text: &str) -> Result<Shortcut, &'static str> {
    let mut modifiers = 0u32;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" if modifiers & 2 == 0 => modifiers |= 2,
            "alt" if modifiers & 1 == 0 => modifiers |= 1,
            "shift" if modifiers & 4 == 0 => modifiers |= 4,
            "win" | "windows" if modifiers & 8 == 0 => modifiers |= 8,
            _ if key.is_none() => key = key_code(part),
            _ => return Err("Use one key and supported modifiers."),
        }
    }
    let key = key.ok_or("Add a letter, number or function key.")?;
    if modifiers & (1 | 2 | 8) == 0 {
        return Err("Add Ctrl, Alt or Win to the shortcut.");
    }
    if matches!(
        (modifiers, key),
        (8, 0x4c) | (3, 0x2e) | (5, 0x09) | (6, 0x1b)
    ) || modifiers & 8 != 0 && matches!(key, 0x4c | 0x55 | 0x52 | 0x44 | 0x45 | 0x49 | 0x58)
    {
        return Err("Windows keeps that shortcut for itself.");
    }
    Ok(Shortcut { modifiers, key })
}

fn key_code(key: &str) -> Option<u32> {
    let upper = key.to_ascii_uppercase();
    if upper.len() == 1 {
        return upper.as_bytes()[0]
            .is_ascii_alphanumeric()
            .then_some(u32::from(upper.as_bytes()[0]));
    }
    let number = upper.strip_prefix('F')?.parse::<u32>().ok()?;
    (1..=24).contains(&number).then_some(0x70 + number - 1)
}

/// Keeps aspect ratio and never enlarges a picture.
pub fn scaled_size(width: u32, height: u32, max_width: u32, max_height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 || max_width == 0 || max_height == 0 {
        return None;
    }
    let scale = (max_width as f64 / width as f64)
        .min(max_height as f64 / height as f64)
        .min(1.0);
    Some((
        (width as f64 * scale).round().max(1.0) as u32,
        (height as f64 * scale).round().max(1.0) as u32,
    ))
}

/// Parses the shortcut into a short label for Settings.
pub fn shortcut_label(text: &str) -> Result<String, &'static str> {
    parse_shortcut(text)?;
    Ok(text
        .split('+')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" + "))
}

/// Captures and saves the foreground window as a PNG in the paste folder.
pub fn capture_to_paste() -> Result<PathBuf, String> {
    let picture = dawsha_winsafe::snap::foreground_picture()?;
    let (width, height) = scaled_size(picture.width, picture.height, MAX_SIDE, MAX_SIDE)
        .ok_or_else(|| "The window has no size to capture.".to_owned())?;
    let rgba = if width == picture.width && height == picture.height {
        picture.rgba
    } else {
        image::imageops::resize(
            &image::RgbaImage::from_raw(picture.width, picture.height, picture.rgba)
                .ok_or_else(|| "The window picture could not be read.".to_owned())?,
            width,
            height,
            image::imageops::FilterType::Lanczos3,
        )
        .into_raw()
    };
    let folder = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    std::fs::create_dir_all(&folder)
        .map_err(|_| "Could not create the paste folder.".to_owned())?;
    let sequence = NEXT_PICTURE.fetch_add(1, Ordering::Relaxed);
    let path = folder.join(format!(
        "window-paste-{}-{sequence}.png",
        std::process::id()
    ));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "Could not save the window picture.".to_owned())?;
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(file),
        &rgba,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|_| "Could not save the window picture.".to_owned())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_supported_shortcut_and_refuses_windows_shortcuts() {
        assert_eq!(
            parse_shortcut(DEFAULT_SHORTCUT).expect("shortcut").key,
            u32::from(b'S')
        );
        assert!(parse_shortcut("Win+L").is_err());
        assert!(parse_shortcut("S").is_err());
    }

    #[test]
    fn scales_to_fit_without_enlarging() {
        assert_eq!(scaled_size(4000, 2000, 1000, 1000), Some((1000, 500)));
        assert_eq!(scaled_size(200, 100, 1000, 1000), Some((200, 100)));
    }
}
