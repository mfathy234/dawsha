//! Where the supervisor listens and keeps its per-launch credential.

use dawsha_core::handshake::Credential;
use dawsha_core::local_path::is_local;
use dawsha_core::portable;
use std::io::{self, Read, Write};
use std::path::PathBuf;

/// Canonicalizes a directory reported by a terminal and returns a plain path without a trailing
/// separator, except for a filesystem root. Invalid or missing folders are ignored, and a network or
/// device path is refused before any file call.
pub fn existing_folder(value: &str) -> Option<String> {
    let path = std::path::Path::new(value);
    if !is_local(path) || !path.is_absolute() {
        return None;
    }
    let canonical = path.canonicalize().ok()?;
    if !is_local(&canonical) || !canonical.is_dir() {
        return None;
    }
    let mut shown = canonical.to_string_lossy().into_owned();
    #[cfg(windows)]
    if let Some(plain) = shown.strip_prefix(r"\\?\") {
        shown = plain.to_owned();
    }
    if canonical.file_name().is_some() {
        while shown.ends_with(['\\', '/']) {
            shown.pop();
        }
    }
    Some(shown)
}

/// Per-user pipe name, so two Windows accounts never share a supervisor. `DAWSHA_NATIVE_PIPE`
/// overrides it, so tests and a second copy never meet the installed supervisor. A portable copy adds
/// its folder to the name, so it never meets an installed one either.
pub fn pipe_name() -> String {
    if let Some(name) = std::env::var("DAWSHA_NATIVE_PIPE")
        .ok()
        .filter(|n| !n.is_empty())
    {
        return name;
    }
    let user = std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "user".into());
    let safe: String = user.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let user = if safe.is_empty() { "user" } else { &safe };
    let copy = portable::root()
        .map(portable::pipe_suffix)
        .unwrap_or_default();
    format!("dawsha-native-{user}{copy}")
}

/// Data folder of the native preview; separate from Electron Dawsha's profile. A portable copy keeps
/// it beside the program.
pub fn data_dir() -> PathBuf {
    portable::data_dir(
        std::env::var_os("DAWSHA_NATIVE_HOME"),
        portable::root(),
        std::env::var_os("LOCALAPPDATA"),
    )
}

fn key_path() -> PathBuf {
    data_dir().join("supervisor.key")
}

/// Creates a fresh random credential for this supervisor launch and stores it for windows to read.
pub fn new_credential() -> io::Result<Credential> {
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| io::Error::other(e.to_string()))?;
    Ok(Credential(key))
}

/// Leaves the credential where a window looks for it. Only for the supervisor that owns the pipe.
pub fn save_credential(credential: &Credential) -> io::Result<()> {
    std::fs::create_dir_all(data_dir())?;
    let mut file = std::fs::File::create(key_path())?;
    file.write_all(&credential.0)?;
    file.sync_all()
}

/// Reads the credential the running supervisor wrote.
pub fn read_credential() -> io::Result<Credential> {
    let mut key = [0u8; 32];
    std::fs::File::open(key_path())?.read_exact(&mut key)?;
    Ok(Credential(key))
}

/// Appends one line to `supervisor.log` in the data folder; logging must never stop the supervisor.
pub fn log(line: &str) {
    let path = data_dir().join("supervisor.log");
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{secs} {line}");
    }
}
