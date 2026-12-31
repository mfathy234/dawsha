//! The optional `dawsha-native` command. On Windows the installer puts it in `bin` beside the app, and Settings puts that
//! folder on the user's PATH; on macOS Settings links it into a folder that is on PATH already. Dawsha 1 keeps the name
//! `dawsha`.

use std::path::PathBuf;

/// What the command is called.
pub const COMMAND: &str = "dawsha-native";
const UNAVAILABLE: &str = "The dawsha-native command comes with the installed app.";

/// The installed copy's `bin` folder; `None` for a portable or development copy, which has none.
#[cfg(not(target_os = "macos"))]
fn folder() -> Option<PathBuf> {
    if dawsha_core::portable::root().is_some() {
        return None;
    }
    let bin = std::env::current_exe().ok()?.parent()?.join("bin");
    bin.join("dawsha-native.cmd").is_file().then_some(bin)
}

/// The command line program inside the installed app; `None` for a portable or development copy.
#[cfg(target_os = "macos")]
fn program() -> Option<PathBuf> {
    if dawsha_core::portable::root().is_some() {
        return None;
    }
    let exe = std::env::current_exe().ok()?;
    let program = crate::mac_install::installed_app(&exe)?.join(mac::PROGRAM);
    program.is_file().then_some(program)
}

/// Whether the command answers in a new terminal; `None` where it is not offered or PATH cannot be read.
pub fn read() -> Option<bool> {
    #[cfg(windows)]
    {
        use dawsha_system::UserPath;
        let folder = folder()?;
        let value = dawsha_system::WindowsUserPath.read().ok()?;
        Some(dawsha_system::path_has(&value, &folder.to_string_lossy()))
    }
    #[cfg(target_os = "macos")]
    {
        let program = program()?;
        Some(mac::is_linked(&mac::folders(), &program))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = folder();
        None
    }
}

/// Adds the command or takes it away, only because the person asked.
pub fn set(on: bool) -> Result<bool, String> {
    #[cfg(windows)]
    {
        let folder = folder().ok_or_else(|| UNAVAILABLE.to_string())?;
        let state = dawsha_system::set_on_path(
            &dawsha_system::WindowsUserPath,
            &folder.to_string_lossy(),
            on,
        )?;
        // Off the window's thread: a program that does not answer holds the broadcast up.
        std::thread::spawn(dawsha_winsafe::broadcast_environment_change);
        Ok(state)
    }
    #[cfg(target_os = "macos")]
    {
        let program = program().ok_or_else(|| UNAVAILABLE.to_string())?;
        let folders = mac::folders();
        if on {
            mac::link(&folders, &program)?;
        } else {
            mac::unlink(&folders)?;
        }
        Ok(mac::is_linked(&folders, &program))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = on;
        Err(UNAVAILABLE.to_string())
    }
}

/// The link to the program in the app. Only a link that Dawsha made is ever replaced or removed.
#[cfg(target_os = "macos")]
mod mac {
    use super::COMMAND;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// The program inside the bundle, which is also how a link of Dawsha's own is known.
    pub(super) const PROGRAM: &str = "Contents/MacOS/dawsha";
    const NO_FOLDER: &str = "Dawsha could not add the command. It needs /opt/homebrew/bin, /usr/local/bin or ~/.local/bin to be on your PATH and writable for you.";

    /// The folders a link may go in: usual ones, and only those a new terminal looks in.
    pub(super) fn folders() -> Vec<PathBuf> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        folders_on(&dawsha_core::mac_env::terminal_path(), home.as_deref())
    }

    pub(super) fn folders_on(path: &str, home: Option<&Path>) -> Vec<PathBuf> {
        let on_path: Vec<PathBuf> = std::env::split_paths(path).collect();
        ["/opt/homebrew/bin", "/usr/local/bin"]
            .into_iter()
            .map(PathBuf::from)
            .chain(home.map(|home| home.join(".local/bin")))
            .filter(|folder| on_path.contains(folder))
            .collect()
    }

    fn is_ours(link: &Path) -> bool {
        fs::read_link(link).is_ok_and(|target| target.ends_with(PROGRAM))
    }

    /// Whether the command starts this copy. A link to where the app was before it moved does not count.
    pub(super) fn is_linked(folders: &[PathBuf], program: &Path) -> bool {
        folders
            .iter()
            .any(|folder| fs::read_link(folder.join(COMMAND)).is_ok_and(|to| to == program))
    }

    /// Links the command into the first folder that lets it.
    pub(super) fn link(folders: &[PathBuf], program: &Path) -> Result<(), String> {
        for folder in folders {
            let link = folder.join(COMMAND);
            if link.symlink_metadata().is_ok() {
                if !is_ours(&link) {
                    return Err(format!(
                        "Another {COMMAND} is already in {}. It was left as it is.",
                        folder.display()
                    ));
                }
                if fs::remove_file(&link).is_err() {
                    continue;
                }
            }
            if std::os::unix::fs::symlink(program, &link).is_ok() {
                return Ok(());
            }
        }
        Err(NO_FOLDER.to_string())
    }

    pub(super) fn unlink(folders: &[PathBuf]) -> Result<(), String> {
        for folder in folders {
            let link = folder.join(COMMAND);
            if is_ours(&link) && fs::remove_file(&link).is_err() {
                return Err(format!(
                    "The command could not be removed from {}.",
                    folder.display()
                ));
            }
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        const APP: &str = "/Applications/Dawsha.app/Contents/MacOS/dawsha";

        /// Two empty folders that go away with the test.
        struct Folders(Vec<PathBuf>);

        impl Folders {
            fn new(name: &str) -> Self {
                let root = std::env::temp_dir()
                    .join(format!("dawsha-cli-path-{name}-{}", std::process::id()));
                let folders = vec![root.join("a"), root.join("b")];
                for folder in &folders {
                    fs::create_dir_all(folder).expect("temp folder");
                }
                Self(folders)
            }
        }

        impl Drop for Folders {
            fn drop(&mut self) {
                let _ = self.0[0].parent().map(fs::remove_dir_all);
            }
        }

        #[test]
        fn only_usual_folders_that_are_on_path_are_used() {
            let home = Some(Path::new("/Users/me"));
            assert_eq!(
                folders_on("/usr/bin:/usr/local/bin:/opt/homebrew/bin", home),
                [Path::new("/opt/homebrew/bin"), Path::new("/usr/local/bin")]
            );
            assert_eq!(
                folders_on("/Users/me/.local/bin:/bin", home),
                [Path::new("/Users/me/.local/bin")]
            );
            assert!(folders_on("/usr/bin:/bin", home).is_empty());
        }

        #[test]
        fn a_link_is_made_replaced_after_a_move_and_removed() {
            let folders = Folders::new("own");
            let program = Path::new(APP);
            let moved = Path::new("/Users/me/Dawsha.app/Contents/MacOS/dawsha");
            link(&folders.0, moved).expect("linked");
            assert!(!is_linked(&folders.0, program));
            link(&folders.0, program).expect("linked again");
            assert!(is_linked(&folders.0, program));
            assert!(!folders.0[1].join(COMMAND).is_symlink());
            unlink(&folders.0).expect("removed");
            assert!(!folders.0[0].join(COMMAND).is_symlink());
        }

        #[test]
        fn what_is_not_ours_is_never_touched() {
            let folders = Folders::new("other");
            let file = folders.0[0].join(COMMAND);
            fs::write(&file, "theirs").expect("their file");
            let link_there = folders.0[1].join(COMMAND);
            std::os::unix::fs::symlink("/usr/bin/true", &link_there).expect("their link");
            assert!(link(&folders.0, Path::new(APP)).is_err());
            assert!(link(&folders.0[1..], Path::new(APP)).is_err());
            unlink(&folders.0).expect("nothing to remove");
            assert_eq!(fs::read(&file).expect("still there"), b"theirs");
            assert!(link_there.is_symlink());
        }

        #[test]
        fn a_folder_that_refuses_is_passed_over() {
            use std::os::unix::fs::PermissionsExt;
            let folders = Folders::new("refuses");
            let mode = |mode| fs::set_permissions(&folders.0[0], fs::Permissions::from_mode(mode));
            mode(0o555).expect("read only");
            let first = link(&folders.0[..1], Path::new(APP));
            let both = link(&folders.0, Path::new(APP));
            mode(0o755).expect("writable again");
            assert_eq!(first, Err(NO_FOLDER.to_string()));
            assert!(both.is_ok() && folders.0[1].join(COMMAND).is_symlink());
        }
    }
}
