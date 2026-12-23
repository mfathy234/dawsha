//! Detects project icons and validates user-picked icon files inside a project.

use std::path::{Path, PathBuf};

const MAX_ICON_BYTES: u64 = 2 * 1024 * 1024;
const PICKABLE: [&str; 6] = ["png", "svg", "ico", "jpg", "jpeg", "webp"];

/// The detected project icon as a short project-relative path.
pub fn detected_icon_label(folder: &str) -> Result<Option<String>, String> {
    if !is_local(folder) {
        return Ok(None);
    }
    let root = std::fs::canonicalize(folder)
        .map_err(|_| "Could not read the project folder.".to_string())?;
    let found = find_icon(&root)?;
    found
        .map(|path| {
            path.strip_prefix(&root)
                .map(|relative| relative.to_string_lossy().replace('\\', "/"))
                .map_err(|_| "The detected icon is outside this project.".to_string())
        })
        .transpose()
}

/// Detects a project icon and returns its plain, confined path for rendering.
pub fn detected_icon_path(folder: &str) -> Result<Option<String>, String> {
    if !is_local(folder) {
        return Ok(None);
    }
    let root = std::fs::canonicalize(folder)
        .map_err(|_| "Could not read the project folder.".to_string())?;
    let Some(found) = find_icon(&root)? else {
        return Ok(None);
    };
    if !found.starts_with(&root) {
        return Ok(None);
    }
    Ok(Some(
        dawsha_services::run_paths::plain_path(found)
            .to_string_lossy()
            .into_owned(),
    ))
}

/// Resolves the saved project icon when valid, otherwise the icon detected in that project.
pub fn resolved_icon_path(folder: &str, selected: Option<&str>) -> Option<String> {
    if !is_local(folder) {
        return None;
    }
    if let Some(path) = selected {
        if let Ok(path) = validate_project_icon(folder, path) {
            return Some(path);
        }
    }
    detected_icon_path(folder).ok().flatten()
}

/// Validates a picked image, resolves links, and returns its plain path inside the project.
pub fn validate_project_icon(folder: &str, path: &str) -> Result<String, String> {
    let root = std::fs::canonicalize(folder)
        .map_err(|_| "Could not read the project folder.".to_string())?;
    let picked =
        std::fs::canonicalize(path).map_err(|_| "That image could not be read.".to_string())?;
    if !picked.starts_with(&root) {
        return Err("Choose an image inside this project folder.".to_string());
    }
    check_file(&picked, true)?;
    Ok(dawsha_services::run_paths::plain_path(picked)
        .to_string_lossy()
        .into_owned())
}

/// A network share is never looked into, so finding icons never contacts another computer.
fn is_local(folder: &str) -> bool {
    dawsha_core::local_path::is_local(Path::new(folder))
}

fn find_icon(root: &Path) -> Result<Option<PathBuf>, String> {
    if let Some(icon) = first_file(root, ".dawsha", &["icon.png", "icon.svg"])? {
        return Ok(Some(icon));
    }
    for directory in ["", "public", "site", "assets"] {
        if let Some(icon) = first_file(
            root,
            directory,
            &["favicon.svg", "favicon.ico", "favicon.png"],
        )? {
            return Ok(Some(icon));
        }
    }
    if let Some(icon) = first_file(root, "build", &["icon.png"])? {
        return Ok(Some(icon));
    }
    if let Some(icon) = first_file(root, "src", &["favicon.svg", "favicon.ico", "favicon.png"])? {
        return Ok(Some(icon));
    }
    let source = root.join("src");
    let Ok(entries) = std::fs::read_dir(&source) else {
        return Ok(None);
    };
    let folders = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    for entry in folders.take(40) {
        if let Some(icon) = first_file(
            root,
            &format!("src/{}", entry.file_name().to_string_lossy()),
            &["favicon.svg", "favicon.ico", "favicon.png"],
        )? {
            return Ok(Some(icon));
        }
    }
    Ok(None)
}

fn first_file(root: &Path, directory: &str, names: &[&str]) -> Result<Option<PathBuf>, String> {
    let base = root.join(directory);
    for name in names {
        let path = base.join(name);
        if !path.exists() {
            continue;
        }
        let real = std::fs::canonicalize(&path)
            .map_err(|_| "Could not read the detected project icon.".to_string())?;
        if !real.starts_with(root) {
            continue;
        }
        if check_file(&real, false).is_ok() {
            return Ok(Some(real));
        }
    }
    Ok(None)
}

fn check_file(path: &Path, picked: bool) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase);
    let allowed = if picked {
        extension
            .as_deref()
            .is_some_and(|extension| PICKABLE.contains(&extension))
    } else {
        extension.as_deref().is_some_and(|extension| {
            ["png", "svg", "ico", "jpg", "jpeg", "webp", "gif"].contains(&extension)
        })
    };
    if !allowed {
        return Err("Use a PNG, SVG, ICO, JPG or WebP image.".to_string());
    }
    let metadata =
        std::fs::metadata(path).map_err(|_| "That image could not be read.".to_string())?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err("That file is empty or not an image.".to_string());
    }
    if metadata.len() > MAX_ICON_BYTES {
        return Err("That image is over 2 MB.".to_string());
    }
    Ok(())
}
