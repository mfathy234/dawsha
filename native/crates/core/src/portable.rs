//! Portable mode: an empty `portable.txt` beside the program keeps all its data in `data` next to it.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The file whose presence beside the program makes a copy portable.
pub const MARKER: &str = "portable.txt";
/// The folder inside the data folder that stands in for the one shared with Electron Dawsha.
const SHARED: &str = "shared";

/// The program's folder when the marker is beside `executable`.
pub fn root_beside(executable: &Path) -> Option<PathBuf> {
    let folder = executable.parent()?;
    folder.join(MARKER).is_file().then(|| folder.to_path_buf())
}

/// The running program's folder when it is a portable copy; looked up once.
pub fn root() -> Option<&'static Path> {
    static ROOT: OnceLock<Option<PathBuf>> = OnceLock::new();
    ROOT.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| root_beside(&exe))
    })
    .as_deref()
}

/// Where the data lives: the override when set, else beside a portable copy, else under the local app data folder.
pub fn data_dir(
    override_dir: Option<OsString>,
    portable: Option<&Path>,
    local_app_data: Option<OsString>,
) -> PathBuf {
    let set = |value: Option<OsString>| value.filter(|v| !v.is_empty()).map(PathBuf::from);
    set(override_dir)
        .or_else(|| portable.map(|root| root.join("data")))
        .or_else(|| set(local_app_data).map(|local| local.join("DawshaNative")))
        .unwrap_or_else(|| std::env::temp_dir().join("DawshaNative"))
}

/// A portable copy's own stand-in for Electron Dawsha's data folder; `None` for an installed copy.
pub fn shared_data_dir() -> Option<PathBuf> {
    root().map(|root| root.join("data").join(SHARED))
}

/// A suffix for pipe names, so two copies in different folders never meet. The same folder gives the
/// same suffix in every build (FNV-1a).
pub fn pipe_suffix(root: &Path) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in root.to_string_lossy().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("-p{hash:016x}")
}

/// Creates the folder and writes a file in it, so a folder that cannot be written is found at start.
pub fn check_writable(folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let probe = folder.join(format!("write-check-{}", std::process::id()));
    std::fs::write(&probe, b"")?;
    std::fs::remove_file(probe)
}
