//! Runs safe actions on image bytes retained from an agent's chat log.

use crate::chat::ChatImageAction;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_IMAGE: AtomicU64 = AtomicU64::new(1);

/// Saves an inline image under a generated name inside the caller's paste folder.
pub fn save_image(folder: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let extension = dawsha_chat::images::image_type(bytes)
        .ok_or_else(|| "The transcript image has an unsupported format.".to_string())?;
    if u64::try_from(bytes.len()).map_err(|_| "The image size could not be checked.")?
        > dawsha_chat::images::MAX_IMAGE_BYTES
    {
        return Err("The transcript image is too large.".into());
    }
    let sequence = NEXT_IMAGE.fetch_add(1, Ordering::Relaxed);
    let name = format!("chat-{}-{sequence}.{extension}", std::process::id());
    dawsha_chat::images::save(folder, &name, bytes)
        .map_err(|error| format!("Could not save the transcript image: {error}"))
}

/// Performs an image action using shared bytes so the window thread does not copy image data.
pub fn run(action: ChatImageAction, bytes: Arc<[u8]>) -> Result<String, String> {
    if action == ChatImageAction::Copy {
        return copy_to_clipboard(&bytes);
    }
    let folder = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    let path = save_image(&folder, &bytes)?;
    match action {
        ChatImageAction::Open => crate::explorer::open(&path)?,
        ChatImageAction::Save => {}
        ChatImageAction::Reveal => crate::explorer::select(&path)?,
        ChatImageAction::Copy => {}
    }
    Ok(match action {
        ChatImageAction::Open => "Opened the transcript image.".into(),
        ChatImageAction::Save => format!("Saved transcript image to {}.", path.display()),
        ChatImageAction::Reveal => "Revealed the transcript image.".into(),
        ChatImageAction::Copy => "Copied the transcript image.".into(),
    })
}

fn copy_to_clipboard(bytes: &[u8]) -> Result<String, String> {
    let decoded = image::load_from_memory(bytes)
        .map_err(|_| "Could not decode the transcript image for copying.".to_string())?
        .to_rgba8();
    let width = usize::try_from(decoded.width())
        .map_err(|_| "The transcript image is too wide to copy.".to_string())?;
    let height = usize::try_from(decoded.height())
        .map_err(|_| "The transcript image is too tall to copy.".to_string())?;
    arboard::Clipboard::new()
        .and_then(|mut clipboard| {
            clipboard.set_image(arboard::ImageData {
                width,
                height,
                bytes: decoded.into_raw().into(),
            })
        })
        .map_err(|error| format!("Could not copy the transcript image: {error}"))?;
    Ok("Copied the transcript image.".into())
}
