//! File and folder names: what the Files explorer accepts, and the path helpers its move and create checks use.

const MAX_NAME_UNITS: usize = 255;

/// Why a file or folder name cannot be used, or None when it is fine. `siblings` are the names already in the folder;
/// `current` is the name the entry has now, which never clashes with itself.
pub fn entry_name_error(name: &str, siblings: &[String], current: Option<&str>) -> Option<String> {
    if name.is_empty() {
        return Some("Enter a name.".to_string());
    }
    if name == "." || name == ".." {
        return Some("That name is not allowed.".to_string());
    }
    if name.chars().any(is_forbidden) {
        return Some(
            "A name cannot contain / \\ : * ? \" < > | or control characters.".to_string(),
        );
    }
    if name.encode_utf16().count() > MAX_NAME_UNITS {
        return Some("That name is too long.".to_string());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some("A name cannot end with a dot or a space.".to_string());
    }
    if name.starts_with(char::is_whitespace) {
        return Some("A name cannot start with a space.".to_string());
    }
    if name.to_lowercase() == ".git" {
        return Some("That name is reserved.".to_string());
    }
    let stem = name.split('.').next().unwrap_or(name);
    if is_reserved_device(stem) {
        return Some(format!("{stem} is a reserved name on Windows."));
    }
    let lower = name.to_lowercase();
    let clash = siblings
        .iter()
        .any(|sibling| sibling.to_lowercase() == lower && Some(sibling.as_str()) != current);
    if clash {
        return Some(format!("{name} already exists here."));
    }
    None
}

fn is_forbidden(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || u32::from(c) < 0x20
}

fn is_reserved_device(stem: &str) -> bool {
    let lower = stem.to_lowercase();
    let mut chars = lower.chars();
    match (lower.len(), chars.next()) {
        (3, Some('c')) => lower == "con",
        (3, Some('p')) => lower == "prn",
        (3, Some('a')) => lower == "aux",
        (3, Some('n')) => lower == "nul",
        (4, Some('c')) => lower.starts_with("com") && is_device_number(&lower[3..]),
        (4, Some('l')) => lower.starts_with("lpt") && is_device_number(&lower[3..]),
        _ => false,
    }
}

fn is_device_number(rest: &str) -> bool {
    matches!(rest.as_bytes(), [b'1'..=b'9'])
}

/// The folder part of a project-relative path, empty for a top-level entry.
pub fn parent_of(path: &str) -> &str {
    path.rfind('/').map_or("", |at| &path[..at])
}

/// The last part of a project-relative path.
pub fn name_of(path: &str) -> &str {
    path.rfind('/').map_or(path, |at| &path[at + 1..])
}

/// Joins a folder and a name with a slash; the root (empty folder) gives the name alone.
pub fn join_path(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_string()
    } else {
        format!("{folder}/{name}")
    }
}

/// Whether `path` is `folder` itself or lies inside it. Both are project-relative with forward slashes.
pub fn is_inside(folder: &str, path: &str) -> bool {
    path == folder || path.starts_with(&format!("{folder}/"))
}

/// Why moving `from` to `to` is refused before the disk is asked, or None. Both are project-relative paths.
pub fn move_error(from: &str, to: &str, from_is_folder: bool) -> Option<String> {
    if from == to {
        return Some("It is already there.".to_string());
    }
    if from_is_folder && is_inside(from, to) {
        return Some("A folder cannot be moved into itself.".to_string());
    }
    entry_name_error(name_of(to), &[], None)
}
