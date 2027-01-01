//! Stages a checked Mac update and starts its replacement helper.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Replaces the old bundle after the window and its sessions end.
pub const HELPER: &str = r#"
stage=$1
old=$2
window=$3
reopen=$4
limit=$5
count=0
while kill -0 "$window" 2>/dev/null; do
    if [ "$count" -ge "$limit" ]; then rm -rf "$stage"; exit 1; fi
    sleep 1
    count=$((count + 1))
done
uid=$(/usr/bin/id -u) || exit 1
supervisor="$old/Contents/MacOS/dawsha-supervisor"
matching() {
    /bin/ps -axo pid=,uid=,comm= | while read -r pid owner path; do
        if [ "$owner" = "$uid" ] && [ "$path" = "$supervisor" ]; then
            printf '%s\n' "$pid"
        fi
    done
}
for pid in $(matching); do kill -TERM "$pid" 2>/dev/null || :; done
count=0
while [ "$count" -lt 5 ]; do
    [ -n "$(matching)" ] || break
    sleep 1
    count=$((count + 1))
done
for pid in $(matching); do kill -KILL "$pid" 2>/dev/null || :; done
if ! mv "$old" "$stage/backup.app"; then rm -rf "$stage"; exit 1; fi
if ! mv "$stage/Dawsha.app" "$old"; then
    if mv "$stage/backup.app" "$old"; then
        rm -rf "$stage"
        if [ "$reopen" = true ]; then /usr/bin/open "$old"; fi
    fi
    exit 1
fi
rm -rf "$stage"
if [ "$reopen" = true ]; then /usr/bin/open "$old"; fi
exit 0
"#;

fn bundle(exe: &Path) -> Option<&Path> {
    exe.parent()?
        .parent()?
        .parent()
        .filter(|path| path.extension().is_some_and(|ext| ext == "app"))
}

/// The bundle a login item or a terminal command may point at. None for a development build, and for a copy that macOS
/// runs from a passing folder because it was opened where it was downloaded.
pub fn installed_app(exe: &Path) -> Option<&Path> {
    let passing = |part: &std::ffi::OsStr| part == "target" || part == "AppTranslocation";
    bundle(exe).filter(|_| !exe.components().any(|part| passing(part.as_os_str())))
}

/// Checks whether a staging folder can be made beside the bundle.
pub fn bundle_writable(exe: &Path) -> bool {
    let Some(parent) = bundle(exe).and_then(Path::parent) else {
        return false;
    };
    let probe = parent.join(format!(".dawsha-write-{}", std::process::id()));
    if fs::create_dir(&probe).is_err() {
        return false;
    }
    let _ = fs::remove_dir(probe);
    true
}

fn staging(parent: &Path) -> Result<PathBuf, String> {
    for number in 0..1000 {
        let path = parent.join(format!(".dawsha-update-{}-{number}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => break,
        }
    }
    Err("The update staging folder could not be created.".into())
}

fn checked(command: &mut Command) -> Result<(), String> {
    if command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
    {
        Ok(())
    } else {
        Err("The update bundle could not be verified.".into())
    }
}

fn plist_value(plist: &Path, key: &str) -> Result<String, String> {
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(plist)
        .output()
        .map_err(|_| "The update bundle could not be verified.".to_string())?;
    if !output.status.success() {
        return Err("The update bundle could not be verified.".into());
    }
    String::from_utf8(output.stdout)
        .map(|value| value.trim().to_string())
        .map_err(|_| "The update bundle could not be verified.".into())
}

/// Unpacks and verifies the update before starting a detached helper.
pub fn start(installer: &Path, version: &str, reopen: bool) -> Result<(), String> {
    let exe =
        std::env::current_exe().map_err(|_| "The current app could not be found.".to_string())?;
    let old = bundle(&exe)
        .ok_or("The current app could not be found.")?
        .canonicalize()
        .map_err(|_| "The current app could not be found.".to_string())?;
    let stage = staging(old.parent().ok_or("The current app could not be found.")?)?;
    let result = (|| {
        checked(
            Command::new("/usr/bin/ditto")
                .args(["-x", "-k"])
                .arg(installer)
                .arg(&stage),
        )?;
        let entries = fs::read_dir(&stage)
            .map_err(|_| "The update bundle could not be verified.")?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "The update bundle could not be verified.")?;
        let new = stage.join("Dawsha.app");
        if entries.len() != 1
            || entries[0].file_name() != "Dawsha.app"
            || !fs::symlink_metadata(&new).is_ok_and(|metadata| metadata.file_type().is_dir())
        {
            return Err("The update bundle could not be verified.".into());
        }
        checked(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&new),
        )?;
        let plist = new.join("Contents/Info.plist");
        if plist_value(&plist, "CFBundleIdentifier")? != "io.github.mfathy234.dawsha.native"
            || plist_value(&plist, "CFBundleShortVersionString")? != version
        {
            return Err("The update bundle has the wrong identity or version.".into());
        }
        Command::new("/bin/sh")
            .args(["-c", HELPER, "dawsha-update"])
            .arg(&stage)
            .arg(&old)
            .arg(std::process::id().to_string())
            .arg(if reopen { "true" } else { "false" })
            .arg("60")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "The update could not be started. Try again later.".to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(stage);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::installed_app;
    use std::path::Path;

    #[test]
    fn only_a_bundle_that_stays_where_it_is_counts_as_installed() {
        let app = |exe: &'static str| installed_app(Path::new(exe));
        assert_eq!(
            app("/Applications/Dawsha.app/Contents/MacOS/dawsha-native"),
            Some(Path::new("/Applications/Dawsha.app"))
        );
        assert_eq!(app("/usr/local/bin/dawsha-native"), None);
        assert_eq!(
            app("/w/target/dist/mac-arm64/Dawsha.app/Contents/MacOS/dawsha-native"),
            None
        );
        assert_eq!(
            app("/private/var/folders/x/T/AppTranslocation/1-2/d/Dawsha.app/Contents/MacOS/dawsha-native"),
            None
        );
    }
}
