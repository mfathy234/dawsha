//! Open at login on macOS: one small file in the person's LaunchAgents folder, which macOS reads when they sign in.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const READ_FAILED: &str = "The macOS login settings could not be read.";
const WRITE_FAILED: &str = "The macOS login settings could not be updated.";

/// The file for `label` in `folder`.
pub fn file(folder: &Path, label: &str) -> PathBuf {
    folder.join(format!("{label}.plist"))
}

/// The file's text. `open` starts the app as Finder does and ends, so the app is no child of launchd, which would end its
/// sessions with it, and an app that already runs is not started twice.
pub fn plist(label: &str, app: &str) -> String {
    let label = escaped(label);
    let app = entry(app);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>AssociatedBundleIdentifiers</key><string>{label}</string>
<key>ProgramArguments</key><array>
<string>/usr/bin/open</string>
{app}
</array>
<key>RunAtLoad</key><true/>
</dict></plist>
"#
    )
}

fn entry(app: &str) -> String {
    format!("<string>{}</string>", escaped(app))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Whether macOS opens `app` at login. A file that names another place, because the app was moved, counts as off.
pub fn read(folder: &Path, label: &str, app: &str) -> Result<bool, String> {
    match fs::read(file(folder, label)) {
        Ok(text) => Ok(String::from_utf8_lossy(&text).contains(&entry(app))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(_) => Err(READ_FAILED.into()),
    }
}

/// Writes or removes the file, then reports what macOS will do at the next login.
pub fn write(folder: &Path, label: &str, app: &str, enabled: bool) -> Result<bool, String> {
    let file = file(folder, label);
    let done = if enabled {
        fs::create_dir_all(folder).and_then(|()| fs::write(file, plist(label, app)))
    } else {
        match fs::remove_file(file) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            removed => removed,
        }
    };
    done.map_err(|_| WRITE_FAILED.to_string())?;
    read(folder, label, app)
}
