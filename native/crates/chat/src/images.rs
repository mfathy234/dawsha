//! Saves and releases temporary image files within a caller-supplied folder.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

/// Maximum accepted image size, matching Electron.
pub const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;

/// Detects supported image formats from their file header, without decoding pixels.
pub fn image_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G', 13, 10, 26, 10]) {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

/// Validates a file size and format by reading at most its first 12 bytes.
pub fn validate(path: &Path) -> io::Result<&'static str> {
    let metadata = fs::metadata(path)?;
    if metadata.len() > MAX_IMAGE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Image is too large.",
        ));
    }
    let mut file = fs::File::open(path)?;
    let mut header = [0; 12];
    use std::io::Read;
    let count = file.read(&mut header)?;
    image_type(&header[..count])
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "Image type is not supported."))
}

/// Copies an image into the chat folder using Electron's content-hash filename pattern.
/// The caller supplies the 12-character SHA-1 prefix to keep hashing policy outside this crate.
pub fn copy_named(folder: &Path, source: &Path, hash_prefix: &str) -> io::Result<PathBuf> {
    let kind = validate(source)?;
    if hash_prefix.len() != 12 || !hash_prefix.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Image hash is invalid.",
        ));
    }
    fs::create_dir_all(folder)?;
    let target = folder.join(format!(
        "chat-{}.{}",
        hash_prefix.to_ascii_lowercase(),
        kind
    ));
    fs::copy(source, &target)?;
    Ok(target)
}

/// Saves bytes under `folder` using a safe single-component filename.
pub fn save(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let file = Path::new(name);
    if file.components().count() != 1
        || !matches!(file.components().next(), Some(Component::Normal(_)))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Image name must be a file name.",
        ));
    }
    fs::create_dir_all(folder)?;
    let path = folder.join(file);
    fs::write(&path, bytes)?;
    Ok(path)
}

/// Deletes a temporary image only when it is a direct child of `folder`.
pub fn release(folder: &Path, path: &Path) -> io::Result<()> {
    let root = fs::canonicalize(folder)?;
    let target = fs::canonicalize(path)?;
    if target.parent() != Some(root.as_path()) || !target.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Image is outside its storage folder.",
        ));
    }
    fs::remove_file(target)
}
