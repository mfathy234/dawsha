//! Dawsha 1's shortcuts on the desktop and the taskbar: they open this app once Dawsha 1 is removed.

use std::path::{Path, PathBuf};

/// One shortcut that opened Dawsha 1, with what it held before and after.
pub struct Moved {
    link: PathBuf,
    before: Vec<u8>,
    after: Vec<u8>,
}

/// Where a person's own shortcuts to an app are. The Start menu's is renamed instead.
pub fn places() -> Vec<PathBuf> {
    let taskbar = std::env::var_os("APPDATA").map(|data| {
        PathBuf::from(data).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
    });
    dawsha_winsafe::shell::desktop_folder()
        .into_iter()
        .chain(taskbar)
        .collect()
}

/// Points every shortcut in `places` that opens `old` at `new`. One that cannot be changed is left alone.
pub fn point(places: &[PathBuf], old: &Path, new: &Path) -> Vec<Moved> {
    let same = |target: &Path| {
        target
            .to_string_lossy()
            .eq_ignore_ascii_case(&old.to_string_lossy())
    };
    places
        .iter()
        .filter_map(|place| std::fs::read_dir(place).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        })
        .filter(|path| dawsha_winsafe::shell::shortcut_target(path).is_some_and(|t| same(&t)))
        .filter_map(|link| {
            let before = std::fs::read(&link).ok()?;
            dawsha_winsafe::shell::point_shortcut(&link, new).ok()?;
            let after = std::fs::read(&link).ok()?;
            Some(Moved {
                link,
                before,
                after,
            })
        })
        .collect()
}

/// Puts back the ones Dawsha 1's uninstaller deleted by their name.
pub fn keep(moved: &[Moved]) -> Result<(), String> {
    moved
        .iter()
        .filter(|one| !one.link.exists())
        .try_for_each(|one| {
            std::fs::write(&one.link, &one.after)
                .map_err(|error| format!("A shortcut was not put back: {error}"))
        })
}

/// Dawsha 1 is still there, so its shortcuts open it again.
pub fn restore(moved: &[Moved]) {
    for one in moved {
        let _ = std::fs::write(&one.link, &one.before);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use dawsha_winsafe::shell::{point_shortcut, shortcut_target};

    #[test]
    fn a_shortcut_to_dawsha_1_opens_this_app_and_others_are_left_alone() {
        let root = std::env::temp_dir().join(format!("dawsha-links-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let program = |name: &str| {
            let path = root.join(name);
            std::fs::write(&path, "").unwrap();
            path
        };
        let (old, new, other) = (program("old.exe"), program("new.exe"), program("other.exe"));
        let (link, theirs) = (root.join("Dawsha.lnk"), root.join("Other.lnk"));
        point_shortcut(&link, &old).unwrap();
        point_shortcut(&theirs, &other).unwrap();
        let opens = |link: &Path, name: &str| {
            shortcut_target(link).is_some_and(|target| target.ends_with(name))
        };
        let real = shortcut_target(&link).unwrap();

        let moved = point(std::slice::from_ref(&root), &real, &new);
        assert_eq!(moved.len(), 1);
        assert!(opens(&link, "new.exe") && opens(&theirs, "other.exe"));
        // The uninstaller deletes it by its name.
        std::fs::remove_file(&link).unwrap();
        keep(&moved).unwrap();
        assert!(opens(&link, "new.exe"));
        restore(&moved);
        assert!(opens(&link, "old.exe"));
        let _ = std::fs::remove_dir_all(root);
    }
}
