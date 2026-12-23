//! The body files the transport writes for responses too large for the window: only those are copied or named.

use std::path::{Path, PathBuf};

/// The real path of a body file this app wrote, or `None` for anything else.
pub fn owned(path: &str) -> Option<PathBuf> {
    if !dawsha_core::local_path::is_local(path.as_ref()) {
        return None;
    }
    let real = std::fs::canonicalize(path).ok()?;
    let folder = std::fs::canonicalize(std::env::temp_dir()).ok()?;
    let name = real.file_name()?.to_str()?;
    let ours = name.starts_with("dawsha-http-") && name.ends_with(".body");
    (ours && real.parent() == Some(folder.as_path()) && real.is_file()).then_some(real)
}

/// Copies a body file to where the person chose; a copy onto itself would empty it.
pub fn save_copy(from: &str, to: &Path) -> Result<(), String> {
    let from = owned(from).ok_or_else(|| "That response file is not available.".to_owned())?;
    if std::fs::canonicalize(to).is_ok_and(|to| to == from) {
        return Ok(());
    }
    std::fs::copy(from, to)
        .map(|_| ())
        .map_err(|_| "The response body could not be saved.".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apps_own_body_files_are_used() {
        let temp = std::env::temp_dir();
        let ours = temp.join(format!("dawsha-http-{}-owned.body", std::process::id()));
        let other = temp.join(format!("dawsha-other-{}.body", std::process::id()));
        std::fs::write(&ours, "body").expect("body file");
        std::fs::write(&other, "secret").expect("other file");
        assert!(owned(&ours.to_string_lossy()).is_some());
        assert!(owned(&other.to_string_lossy()).is_none());
        assert!(owned("\\\\server\\share\\dawsha-http-1.body").is_none());
        let _ = save_copy(&ours.to_string_lossy(), &ours);
        assert_eq!(std::fs::read_to_string(&ours).expect("still there"), "body");
        let _ = std::fs::remove_file(ours);
        let _ = std::fs::remove_file(other);
    }
}
