//! Runs safe actions on image bytes retained from an agent's chat log.

use crate::chat::ChatImageAction;
use sha2::Digest;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Saves an inline image under a content-derived name inside the caller's paste folder.
pub fn save_image(folder: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let extension = dawsha_chat::images::image_type(bytes)
        .ok_or_else(|| "The transcript image has an unsupported format.".to_string())?;
    if u64::try_from(bytes.len()).map_err(|_| "The image size could not be checked.")?
        > dawsha_chat::images::MAX_IMAGE_BYTES
    {
        return Err("The transcript image is too large.".into());
    }
    let digest = sha2::Sha256::digest(bytes);
    let name = format!("chat-{}.{}", hex_digest(&digest), extension);
    let path = folder.join(name);
    if path.exists() {
        let existing = std::fs::read(&path)
            .map_err(|error| format!("Could not check the saved transcript image: {error}"))?;
        if existing == bytes {
            return Ok(path);
        }
        return Err("A different image already uses this saved name.".into());
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "The transcript image name could not be created.".to_string())?;
    dawsha_chat::images::save(folder, name, bytes)
        .map_err(|error| format!("Could not save the transcript image: {error}"))?;
    Ok(path)
}

/// Performs an image action using shared bytes so the window thread does not copy image data.
pub fn run(
    action: ChatImageAction,
    bytes: Arc<[u8]>,
    source: Option<PathBuf>,
    project: Option<PathBuf>,
) -> Result<String, String> {
    if action == ChatImageAction::Copy {
        return copy_to_clipboard(&bytes);
    }
    let folder = std::env::var_os("DAWSHA_PASTE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("dawsha-paste"));
    let path = match (source, project) {
        (Some(source), Some(project)) => match (source.canonicalize(), project.canonicalize()) {
            (Ok(source), Ok(project)) if source.starts_with(&project) => source,
            _ => save_image(&folder, &bytes)?,
        },
        _ => save_image(&folder, &bytes)?,
    };
    match action {
        ChatImageAction::Open => crate::explorer::open(&path)?,
        ChatImageAction::Reveal => crate::explorer::select(&path)?,
        ChatImageAction::Copy => {}
    }
    Ok(match action {
        ChatImageAction::Open => "Opened the transcript image.".into(),
        ChatImageAction::Reveal => "Revealed the transcript image.".into(),
        ChatImageAction::Copy => "Copied the transcript image.".into(),
    })
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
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
