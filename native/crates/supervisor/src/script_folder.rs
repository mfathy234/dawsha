//! The private folder holding one session's shell startup files, and the sweep of left-over ones.

use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Only folders named with this prefix, a process id and a random part are ever swept.
const PREFIX: &str = "dawsha-native-shell-";
const RANDOM_BYTES: usize = 16;

/// A session-owned folder containing injected shell startup scripts.
pub struct ScriptFolder(PathBuf);

impl ScriptFolder {
    /// Creates a folder with an unguessable name under `root`, open to this user only.
    pub fn create(root: &Path) -> io::Result<Self> {
        let mut bytes = [0u8; RANDOM_BYTES];
        getrandom::fill(&mut bytes).map_err(|_| io::Error::other("no secure random source"))?;
        let mut name = format!("{PREFIX}{}-", std::process::id());
        for byte in bytes {
            write!(&mut name, "{byte:02x}").map_err(io::Error::other)?;
        }
        let path = root.join(name);
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path)?;
        Ok(Self(path))
    }

    /// The private folder containing the startup scripts.
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes one new startup file that only this user can read.
    pub fn write(&self, name: &str, contents: &str) -> io::Result<PathBuf> {
        let path = self.0.join(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(&path)?.write_all(contents.as_bytes())?;
        Ok(path)
    }

    /// Removes the private script folder when its session ends.
    pub fn remove(self) -> io::Result<()> {
        match std::fs::remove_dir_all(&self.0) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        }
    }
}

impl Drop for ScriptFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Removes the script folders under `root` whose supervisor, named in the folder, no longer runs.
/// Anything else, including a link or junction with a matching name, is left alone.
pub fn remove_left_over(root: &Path, running: impl Fn(u32) -> bool) -> io::Result<()> {
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        let Some(owner) = entry.file_name().to_str().and_then(owner) else {
            continue;
        };
        let path = entry.path();
        if running(owner) || !is_plain_folder(&path) {
            continue;
        }
        if let Err(error) = std::fs::remove_dir_all(&path) {
            crate::paths::log(&format!("could not remove old shell files: {error}"));
        }
    }
    Ok(())
}

fn owner(name: &str) -> Option<u32> {
    let (pid, random) = name.strip_prefix(PREFIX)?.split_once('-')?;
    let ours = random.len() == RANDOM_BYTES * 2
        && random.bytes().all(|byte| byte.is_ascii_hexdigit())
        && pid.bytes().all(|byte| byte.is_ascii_digit());
    pid.parse().ok().filter(|_| ours)
}

fn is_plain_folder(path: &Path) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        const REPARSE_POINT: u32 = 0x400;
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & REPARSE_POINT != 0 {
            return false;
        }
    }
    metadata.is_dir() && !metadata.file_type().is_symlink()
}
