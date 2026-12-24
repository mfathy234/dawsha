//! A comparable form of a folder path, used as the key of file-watch events: forward slashes, no trailing slash, lower case for Windows paths.

/// The comparable key of a folder. Windows drive and UNC paths are case-insensitive, so they are lower-cased.
pub fn normalize_folder(folder: &str) -> String {
    let slashed = folder.replace('\\', "/");
    let trimmed = slashed.trim_end_matches('/');
    let key = if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    };
    if is_windows_style(&key) {
        key.to_lowercase()
    } else {
        key
    }
}

fn is_windows_style(key: &str) -> bool {
    let bytes = key.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    drive || key.starts_with("//")
}
