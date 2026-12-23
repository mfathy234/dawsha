//! Saves an image from the system clipboard into Dawsha's temporary paste folder.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_PASTE: AtomicU64 = AtomicU64::new(1);

/// The most copied files attached by one paste.
const FILES_MAX: usize = 20;

/// The files copied in Explorer, by path, else the clipboard's image saved as a file.
pub fn copied_or_image() -> Result<Vec<PathBuf>, String> {
    let copied = arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get().file_list())
        .unwrap_or_default();
    if copied.is_empty() {
        return Ok(save_clipboard_image()?.into_iter().collect());
    }
    Ok(copied.into_iter().take(FILES_MAX).collect())
}

/// Reads and saves the clipboard image, returning `None` when the clipboard has no image.
pub fn save_clipboard_image() -> Result<Option<PathBuf>, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| format!("Could not read the clipboard: {error}"))?;
    let Ok(data) = clipboard.get_image() else {
        return Ok(None);
    };
    let width =
        u32::try_from(data.width).map_err(|_| "The clipboard image is too wide.".to_string())?;
    let height =
        u32::try_from(data.height).map_err(|_| "The clipboard image is too tall.".to_string())?;
    let folder = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("Could not create the paste folder: {error}"))?;
    let sequence = NEXT_PASTE.fetch_add(1, Ordering::Relaxed);
    let path = folder.join(format!("paste-{}-{sequence}.png", std::process::id()));
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| format!("Could not save the clipboard image: {error}"))?;
    let encoder = image::codecs::png::PngEncoder::new(file);
    image::ImageEncoder::write_image(
        encoder,
        &data.bytes,
        width,
        height,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|error| format!("Could not encode the clipboard image: {error}"))?;
    Ok(Some(path))
}
