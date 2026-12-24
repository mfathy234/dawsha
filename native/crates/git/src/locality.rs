//! Keeps git on this PC. A repository from an archive or a USB stick can name a network folder as its data, and only
//! opening that folder makes Windows send the person's login proof to its host.

use crate::parse_gitdir_file;
use dawsha_core::local_path::{is_local, stays_local};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const LEVELS_MAX: usize = 40;
const FILE_MAX: u64 = 1024 * 1024;
const REFUSED: &str =
    "This folder's Git data points at another computer, so Dawsha does not open it.";

/// Options that stop a repository's own settings from starting a program when git only reads it.
pub const READ_ONLY_SAFE: [&str; 2] = ["-c", "core.fsmonitor=false"];

/// Refuses a folder whose repository would take git to another computer. A project the person opened on a network
/// share is their own choice and is let through.
pub fn check_local(folder: &Path) -> Result<(), String> {
    if !is_local(folder) {
        return Ok(());
    }
    for holder in folder.ancestors().take(LEVELS_MAX) {
        let link = holder.join(".git");
        let Ok(info) = fs::symlink_metadata(&link) else {
            continue;
        };
        if !stays_local(&link) {
            return Err(REFUSED.into());
        }
        let data = if info.is_file() {
            let text = read(&link).unwrap_or_default();
            if !text.trim_start().starts_with("gitdir:") {
                return Ok(());
            }
            match parse_gitdir_file(&text, holder) {
                Some(data) => data,
                None => return Err(REFUSED.into()),
            }
        } else {
            link
        };
        return if data_is_local(&data) {
            Ok(())
        } else {
            Err(REFUSED.into())
        };
    }
    Ok(())
}

fn data_is_local(data: &Path) -> bool {
    if !stays_local(data) {
        return false;
    }
    let common = match read(&data.join("commondir")) {
        Some(text) => {
            let named = PathBuf::from(text.trim());
            if !is_local(&named) {
                return false;
            }
            data.join(named)
        }
        None => data.to_path_buf(),
    };
    stays_local(&common)
        && settings_are_local(&common.join("config"))
        && settings_are_local(&data.join("config.worktree"))
        && other_objects_are_local(&common.join("objects").join("info").join("alternates"))
}

/// Whether no setting but a remote's address names a network folder. `core.worktree` and `include.path` are opened by
/// every command; a remote only when the person fetches or pushes.
fn settings_are_local(config: &Path) -> bool {
    if !stays_local(config) {
        return false;
    }
    read(config).unwrap_or_default().lines().all(|line| {
        let Some((key, value)) = line.split_once('=') else {
            return true;
        };
        let key = key.rsplit(']').next().unwrap_or(key).trim();
        let value = value.trim().trim_start_matches('"');
        key.eq_ignore_ascii_case("url")
            || key.eq_ignore_ascii_case("pushurl")
            || !names_a_share(value)
    })
}

fn other_objects_are_local(alternates: &Path) -> bool {
    stays_local(alternates)
        && read(alternates)
            .unwrap_or_default()
            .lines()
            .all(|line| !names_a_share(line.trim().trim_start_matches('"')))
}

fn names_a_share(value: &str) -> bool {
    // A settings file writes a backslash as two.
    !is_local(Path::new(value))
}

fn read(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(FILE_MAX)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
