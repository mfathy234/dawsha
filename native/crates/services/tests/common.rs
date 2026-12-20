//! Temp-folder fixtures shared by the services tests. Every folder lives under the system temp dir and is removed on drop.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A temporary folder tree removed when dropped.
pub struct TempTree {
    root: PathBuf,
}

impl TempTree {
    /// Creates an empty folder named after this process and a counter.
    pub fn new(label: &str) -> Self {
        let index = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "dawsha-services-{label}-{}-{index}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp root");
        Self {
            root: long_path(root),
        }
    }

    /// Creates a tree with the given relative files, each written with its text.
    pub fn with_files(label: &str, files: &[(&str, &str)]) -> Self {
        let tree = Self::new(label);
        for (file, text) in files {
            tree.write(file, text);
        }
        tree
    }

    /// The folder itself.
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// Joins a relative path onto the folder.
    pub fn join(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// Writes one file, creating its parent folders.
    pub fn write(&self, relative: &str, text: &str) {
        let file = self.root.join(relative);
        fs::create_dir_all(file.parent().expect("parent")).expect("create parent");
        fs::write(file, text).expect("write fixture file");
    }

    /// Creates a directory junction at `link` pointing at `target` (Windows) or a symlink elsewhere.
    pub fn link_dir(&self, link: &str, target: &Path) {
        let link_path = self.root.join(link);
        let status = if cfg!(windows) {
            Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&link_path)
                .arg(target)
                .status()
        } else {
            Command::new("ln")
                .arg("-s")
                .arg(target)
                .arg(&link_path)
                .status()
        };
        assert!(status.map(|s| s.success()).unwrap_or(false), "create link");
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The folder's real long path: CI temp folders can be 8.3 short names (RUNNER~1), which
/// git and canonical-path checks report in their long form.
fn long_path(path: std::path::PathBuf) -> std::path::PathBuf {
    let real = std::fs::canonicalize(&path).expect("the folder's real path");
    let text = real.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(plain) => std::path::PathBuf::from(plain),
        None => real.clone(),
    }
}
