//! Detects project icons and validates user-picked icon files inside a project.

use dawsha_core::local_path::stays_local;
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

/// Folders a web or desktop app serves its own icon from.
const PUBLIC: [&str; 7] = [
    "public", "site", "assets", "app", "static", "wwwroot", "docs",
];
const NAMES: [&str; 9] = [
    "favicon.svg",
    "favicon.ico",
    "favicon.png",
    "icon.svg",
    "icon.png",
    "icon.ico",
    "apple-touch-icon.png",
    "logo.svg",
    "logo.png",
];
const FAVICONS: [&str; 3] = ["favicon.svg", "favicon.ico", "favicon.png"];
const BRAND: [&str; 2] = ["apple-touch-icon.png", "logo.svg"];
const SKIPPED: [&str; 6] = ["node_modules", "bin", "obj", ".git", "dist", "target"];
/// The most directory entries one search reads.
const MAX_ENTRIES: usize = 400;
/// A picture wider than this against its height is a wordmark.
const MAX_ASPECT: f32 = 2.2;
/// The sizes and SHA-256 of the icons the .NET web templates ship.
const TEMPLATES: [(u64, &str); 4] = [
    (
        1148,
        "e265ac0f2dda1e5dfa65b1adf330722bb3ef7789115283604d8cd19f098f1f08",
    ),
    (
        5430,
        "26dc5ff4bfb9213291735808465e156d4a4691135f3815e3613761243e1f69c3",
    ),
    (
        2626,
        "0dba506aaebc6526f92283e8b0112b33541605fb1b4f1a49aa15344448bac0fe",
    ),
    (
        6311,
        "a04a3a77e2aa5f97e3c5389993fc3d341dcc8b4fb2712e722f008ac2be0891b0",
    ),
];
/// The sizes of the Angular template's favicon, old and new; only trusted beside an `angular.json`.
const ANGULAR_SIZES: [u64; 2] = [948, 15086];

fn find_icon(root: &Path) -> Result<Option<PathBuf>, String> {
    if let Some(icon) = first_file(root, ".dawsha", &["icon.png", "icon.svg"])? {
        return Ok(Some(icon));
    }
    for directory in ["", "public", "site", "assets"] {
        if let Some(icon) = first_file(root, directory, &FAVICONS)? {
            return Ok(Some(icon));
        }
    }
    if let Some(icon) = first_file(root, "build", &["icon.png"])? {
        return Ok(Some(icon));
    }
    if let Some(icon) = first_file(root, "src", &FAVICONS)? {
        return Ok(Some(icon));
    }
    let mut left = MAX_ENTRIES;
    let source = if stays_local(&root.join("src")) && root.join("src").is_dir() {
        "src"
    } else {
        "Src"
    };
    let sources = folders(root, source, &mut left);
    for folder in sources.iter().take(40) {
        if let Some(icon) = first_file(root, folder, &FAVICONS)? {
            return Ok(Some(icon));
        }
    }
    if let Some(icon) = app_icon(root, &mut left)? {
        return Ok(Some(icon));
    }
    web_project_icon(root, &sources, &mut left)
}

/// The places a web or desktop app keeps its icon at the top of a project.
fn app_icon(root: &Path, left: &mut usize) -> Result<Option<PathBuf>, String> {
    for directory in PUBLIC {
        if let Some(icon) = first_file(root, directory, &NAMES)? {
            return Ok(Some(icon));
        }
    }
    if let Some(icon) = first_file(root, "src-tauri/icons", &["icon.png", "icon.ico"])? {
        return Ok(Some(icon));
    }
    let mut own = listed(root, "app/src-tauri/icons", left, false);
    own.sort_by_key(|name| {
        let preferred = ["icon.png", "icon.ico", "128x128.png"];
        let at = preferred.iter().position(|wanted| wanted == name);
        (at.unwrap_or(preferred.len()), name.clone())
    });
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    if let Some(icon) = first_file(root, "app/src-tauri/icons", &own)? {
        return Ok(Some(icon));
    }
    if let Some(icon) = first_file(root, "wwwroot/assets/brand", &BRAND)? {
        return Ok(Some(icon));
    }
    first_file(root, "", &["icon.png"])
}

/// The served folders of the projects under `src`, then of those one level deeper.
fn web_project_icon(
    root: &Path,
    sources: &[String],
    left: &mut usize,
) -> Result<Option<PathBuf>, String> {
    for project in sources {
        if let Some(icon) = served_icon(root, project)? {
            return Ok(Some(icon));
        }
    }
    for group in sources {
        for project in folders(root, group, left) {
            if let Some(icon) = served_icon(root, &project)? {
                return Ok(Some(icon));
            }
        }
    }
    Ok(None)
}

fn served_icon(root: &Path, project: &str) -> Result<Option<PathBuf>, String> {
    for served in ["wwwroot", "public"] {
        let directory = format!("{project}/{served}");
        let folder = root.join(&directory);
        if !stays_local(&folder) || !folder.is_dir() {
            continue;
        }
        if let Some(icon) = first_file(root, &directory, &NAMES)? {
            return Ok(Some(icon));
        }
        if let Some(icon) = first_file(root, &format!("{directory}/assets/brand"), &BRAND)? {
            return Ok(Some(icon));
        }
    }
    Ok(None)
}

/// The names of the folders (or files) in `directory`, within what is left of the entry budget.
fn listed(root: &Path, directory: &str, left: &mut usize, folders: bool) -> Vec<String> {
    let base = root.join(directory);
    let inside =
        stays_local(&base) && std::fs::canonicalize(&base).is_ok_and(|real| real.starts_with(root));
    let Some(entries) = inside.then(|| std::fs::read_dir(&base).ok()).flatten() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for entry in entries.flatten() {
        if *left == 0 {
            break;
        }
        *left -= 1;
        if entry.file_type().is_ok_and(|kind| kind.is_dir() == folders) {
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    names.sort();
    names
}

fn folders(root: &Path, directory: &str, left: &mut usize) -> Vec<String> {
    listed(root, directory, left, true)
        .into_iter()
        .filter(|name| !SKIPPED.iter().any(|skip| name.eq_ignore_ascii_case(skip)))
        .map(|name| format!("{directory}/{name}"))
        .collect()
}

fn first_file(root: &Path, directory: &str, names: &[&str]) -> Result<Option<PathBuf>, String> {
    let base = root.join(directory);
    for name in names {
        let path = base.join(name);
        // A link to a network share is refused before the share is asked.
        if !stays_local(&path) || !path.exists() {
            continue;
        }
        let real = std::fs::canonicalize(&path)
            .map_err(|_| "Could not read the detected project icon.".to_string())?;
        if !real.starts_with(root) {
            continue;
        }
        // An icon the owner put in `.dawsha` is taken as it is.
        if check_file(&real, false).is_ok() && (directory == ".dawsha" || fits(root, &real)) {
            return Ok(Some(real));
        }
    }
    Ok(None)
}

/// Whether a found picture is an icon: not a wordmark and not one a project template ships.
fn fits(root: &Path, path: &Path) -> bool {
    let wide = crate::project_picture::dimensions(path)
        .is_some_and(|(width, height)| width > height * MAX_ASPECT);
    !wide && !from_template(root, path)
}

fn from_template(root: &Path, path: &Path) -> bool {
    use sha2::{Digest, Sha256};
    let Ok(length) = std::fs::metadata(path).map(|data| data.len()) else {
        return false;
    };
    let angular = ANGULAR_SIZES.contains(&length)
        && path.ends_with("favicon.ico")
        && path
            .ancestors()
            .skip(1)
            .take_while(|folder| folder.starts_with(root))
            .any(|folder| folder.join("angular.json").is_file());
    if angular {
        return true;
    }
    let known = TEMPLATES.iter().any(|(size, _)| *size == length);
    let vite = path.extension().is_some_and(|kind| kind == "svg");
    if !known && !vite {
        return false;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return false;
    };
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let marked = vite && bytes.windows(14).any(|part| part == b"iconify--logos");
    marked || TEMPLATES.iter().any(|(_, known)| *known == hash)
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
