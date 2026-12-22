//! Path formatting for Windows programs that cannot accept canonical extended-length paths.

use std::path::{Path, PathBuf};

/// Removes Windows' extended-length prefix for display and shell launch arguments.
pub fn plain_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let Some(value) = path.to_str() else {
            return path.to_path_buf();
        };
        if let Some(unc) = value.strip_prefix("\\\\?\\UNC\\") {
            return PathBuf::from(format!("\\\\{unc}"));
        }
        if let Some(plain) = value.strip_prefix("\\\\?\\") {
            return PathBuf::from(plain);
        }
    }
    path.to_path_buf()
}

#[cfg(all(test, windows))]
mod tests {
    use super::plain_path;
    use std::path::Path;

    #[test]
    fn removes_extended_drive_and_unc_prefixes() {
        assert_eq!(
            plain_path(Path::new(r"\\?\C:\Users\Test\rules.md")),
            Path::new(r"C:\Users\Test\rules.md")
        );
        assert_eq!(
            plain_path(Path::new(r"\\?\UNC\server\share\usage.csv")),
            Path::new(r"\\server\share\usage.csv")
        );
    }
}
