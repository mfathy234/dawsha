//! Shared helpers for the debug crate tests: temp folders under the system temp dir, named by process id.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

/// A new, empty, canonical folder for one test. It is removed first when it already exists.
pub fn temp_folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("dawsha-debug-{}-{}", std::process::id(), name));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).expect("create temp folder");
    fs::canonicalize(&path).expect("canonical temp folder")
}

/// The canonical folder as text, the way the services pass folders around.
pub fn folder_text(path: &Path) -> String {
    path.to_string_lossy().to_string()
}
