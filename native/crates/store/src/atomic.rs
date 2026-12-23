//! Writes a file through a temporary sibling, so a crash never leaves a half-written file in place.
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Replaces `path` with `contents`: the bytes go to `<name>.tmp` in the same folder, then that file is renamed over `path`.
pub fn write_atomic(path: &Path, contents: &[u8]) -> io::Result<()> {
    let temporary = temporary_path(path);
    // On disk before the rename: a power cut must not leave an empty file under the real name.
    let result = std::fs::File::create(&temporary)
        .and_then(|mut file| {
            file.write_all(contents)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temporary, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    path.with_file_name(name)
}
