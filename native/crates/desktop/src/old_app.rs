//! Dawsha 1 on this PC: whether it is installed, removing it with its own uninstaller, and the name this
//! app takes once it is gone. What the registry says is untrusted: nothing is started that does not pass
//! [`choose`].

use crate::old_shortcuts;
use dawsha_core::local_path::{is_local, stays_local};
use dawsha_system::installed_apps::{
    forget_program, read_value, write_existing_value, Hive, UNINSTALL_KEY,
};
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use std::time::{Duration, Instant};

/// Its installer's key name, made from the app id, so it is the same on every PC.
const ID: &str = "c6cd1757-5d34-516a-8aec-6259feb82845";
const PUBLISHER: &str = "Mohamed Fathy";
const UNINSTALLER: &str = "Uninstall Dawsha.exe";
const PROGRAM: &str = "Dawsha.exe";
/// Left beside this app by the installer when Dawsha 1's updater ran it for the first time.
const GREETING: &str = "from-dawsha-1";
const OUR_KEY: &str = "Dawsha2";
const LIMIT: Duration = Duration::from_secs(180);
const PAUSE: Duration = Duration::from_millis(500);
const CLOSING: Duration = Duration::from_secs(15);
const OPEN: &str = "Dawsha 1 is open. Close it, from the tray too, then try again.";

/// What the registry holds about Dawsha 1.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub display_name: String,
    pub version: String,
    pub publisher: String,
    pub uninstall: String,
    /// The folder its uninstaller empties, kept under the app's own key.
    pub install_location: Option<String>,
}

/// An installation that may be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OldApp {
    pub name: String,
    pub folder: PathBuf,
    pub uninstaller: PathBuf,
}

fn uninstall_key(id: &str) -> String {
    format!(r"{UNINSTALL_KEY}\{id}")
}

pub fn read_entry() -> Option<Entry> {
    let key = uninstall_key(ID);
    let value = |name| read_value(Hive::CurrentUser, &key, name).unwrap_or_default();
    let entry = Entry {
        display_name: value("DisplayName"),
        version: value("DisplayVersion"),
        publisher: value("Publisher"),
        uninstall: value("UninstallString"),
        install_location: read_value(
            Hive::CurrentUser,
            &format!(r"Software\{ID}"),
            "InstallLocation",
        ),
    };
    (!entry.display_name.is_empty()).then_some(entry)
}

/// Whether the entry is Dawsha 1's: its name, version and publisher.
fn named(entry: &Entry) -> bool {
    let parts: Vec<&str> = entry.version.split('.').collect();
    let numbers = parts.len() == 3
        && parts
            .iter()
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()));
    numbers
        && parts[0] == "1"
        && entry.publisher == PUBLISHER
        && entry.display_name == format!("Dawsha {}", entry.version)
}

/// "Dawsha 1.16.6" while it is installed for this user.
pub fn installed_name() -> Option<String> {
    read_entry().filter(named).map(|entry| entry.display_name)
}

fn installed_anywhere() -> bool {
    [Hive::CurrentUser, Hive::LocalMachine]
        .into_iter()
        .any(|hive| read_value(hive, &uninstall_key(ID), "DisplayName").is_some())
}

fn lower(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\").to_lowercase();
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.trim_end_matches('\\').to_string()
}

/// `child` is `parent` or lies under it, as written or once links are resolved.
fn inside(child: &Path, parent: &Path) -> bool {
    let under = |child: &Path, parent: &Path| {
        format!("{}\\", lower(child)).starts_with(&format!("{}\\", lower(parent)))
    };
    let real = |path: &Path| {
        (is_local(path) && stays_local(path))
            .then(|| std::fs::canonicalize(path).ok())
            .flatten()
            .unwrap_or_else(|| path.to_path_buf())
    };
    under(child, parent) || under(&real(child), &real(parent))
}

fn on_a_drive(path: &Path) -> bool {
    let drive = matches!(
        path.components().next(),
        Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
    );
    drive && path.is_absolute() && !path.components().any(|part| part == Component::ParentDir)
}

/// The installation the entry names, only when its uninstaller is safe to run. `ours` are this app's
/// own folders: none may be removed with it, and the uninstaller may not lie in one.
pub fn choose(entry: &Entry, ours: &[PathBuf]) -> Result<OldApp, String> {
    let refused = |why: &str| {
        Err(format!(
            "{why} Remove Dawsha 1 from Windows Settings, Apps instead."
        ))
    };
    if !named(entry) {
        return refused("The entry in the list of installed apps is not Dawsha 1's.");
    }
    // Only the quoted program is taken; the registry's own arguments are never used.
    let Some((quoted, _)) = entry
        .uninstall
        .strip_prefix('"')
        .and_then(|rest| rest.split_once('"'))
    else {
        return refused("Its uninstaller is not named clearly.");
    };
    let uninstaller = PathBuf::from(quoted);
    let folder = match uninstaller.parent() {
        Some(folder)
            if uninstaller
                .file_name()
                .is_some_and(|name| name == UNINSTALLER)
                && on_a_drive(&uninstaller)
                && folder.parent().is_some() =>
        {
            folder.to_path_buf()
        }
        _ => return refused("Its uninstaller is not where Dawsha 1 puts it."),
    };
    if !is_local(&uninstaller) || !stays_local(&uninstaller) {
        return refused("Its uninstaller is not on this PC.");
    }
    if !uninstaller.is_file() {
        return refused("Its uninstaller is missing.");
    }
    // The uninstaller empties this folder, whatever folder it was started from.
    if entry
        .install_location
        .as_deref()
        .is_some_and(|kept| !kept.is_empty() && lower(Path::new(kept)) != lower(&folder))
    {
        return refused("The registry names two different folders for Dawsha 1.");
    }
    if ours
        .iter()
        .any(|own| inside(own, &folder) || inside(&folder, own))
    {
        return refused("Dawsha 1's folder and this app's folders overlap.");
    }
    Ok(OldApp {
        name: entry.display_name.clone(),
        folder,
        uninstaller,
    })
}

/// Refuses while anything runs that the uninstaller would end. It closes every program whose path only
/// begins with its folder's text, so a neighbour folder named alike counts too.
///
/// `closing` says the person agreed that Dawsha 1 itself is closed.
pub fn in_the_way(
    folder: &Path,
    running: &[(String, Option<PathBuf>)],
    closing: bool,
) -> Result<(), String> {
    let prefix = lower(folder);
    for (image, path) in running {
        match path {
            Some(path) if closing && inside(path, folder) => {}
            None if closing && image.eq_ignore_ascii_case(PROGRAM) => {}
            Some(path) if lower(path).starts_with(&prefix) => {
                return Err(if inside(path, folder) {
                    OPEN.into()
                } else {
                    format!(
                        "Dawsha 1's uninstaller would also close {}, because its folder's name begins the same way. Install Dawsha 2 in another folder, or close that program, then try again.",
                        path.display()
                    )
                });
            }
            None if image.eq_ignore_ascii_case(PROGRAM) => return Err(OPEN.into()),
            _ => {}
        }
    }
    Ok(())
}

fn running() -> Result<Vec<(String, Option<PathBuf>)>, String> {
    let processes = dawsha_winsafe::process_tree::process_snapshot()
        .ok_or("Windows did not list the running programs, so nothing was removed.")?;
    Ok(processes
        .into_iter()
        .map(|process| {
            let path = dawsha_winsafe::process_tree::process_image(process.pid);
            (process.image, path)
        })
        .collect())
}

/// Starts the uninstaller itself, silently, and waits until `gone` says it has finished its work. The
/// program it starts copies itself elsewhere and returns at once.
fn run_and_wait(uninstaller: &Path, gone: impl Fn() -> bool) -> Result<(), String> {
    let mut child = Command::new(uninstaller)
        .args(["/currentuser", "/S"])
        .current_dir(std::env::temp_dir())
        .spawn()
        .map_err(|error| format!("Dawsha 1's uninstaller did not start: {error}"))?;
    let started = Instant::now();
    loop {
        if gone() {
            return Ok(());
        }
        if matches!(child.try_wait(), Ok(Some(status)) if !status.success()) {
            return Err(
                "Dawsha 1's uninstaller stopped with an error. It is still installed.".into(),
            );
        }
        if started.elapsed() >= LIMIT {
            return Err(
                "Dawsha 1's uninstaller did not finish within 3 minutes, and Dawsha 1 is still here. Look in Windows Settings, Apps."
                    .into(),
            );
        }
        std::thread::sleep(PAUSE);
    }
}

fn own_folder() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Removes the Dawsha 1 the person was asked about. It blocks, so it is run off the window's thread. The
/// answer holds a note when this app could not take the plain name or a shortcut.
pub fn remove(asked: &str, closing: bool) -> Result<Option<String>, String> {
    let entry = read_entry().ok_or("Dawsha 1 is not in the list of installed apps any more.")?;
    if entry.display_name != asked {
        return Err("Dawsha 1 changed since you were asked. Nothing was removed.".into());
    }
    let own = own_folder().ok_or("This app's own folder is unknown, so nothing was removed.")?;
    let ours = [
        own.clone(),
        dawsha_supervisor::paths::data_dir(),
        dawsha_recordings::paths::user_data_dir(),
    ];
    let old = choose(&entry, &ours)?;
    in_the_way(&old.folder, &running()?, closing)?;
    let program = old.folder.join(PROGRAM);
    let new = std::env::current_exe().map_err(|_| "This app's own program is unknown.")?;
    let places = if is_installed(&own) {
        old_shortcuts::places()
    } else {
        Vec::new()
    };
    let shortcuts = old_shortcuts::point(&places, &program, &new);
    let removed = run_and_wait(&old.uninstaller, || {
        read_entry().is_none() && !program.exists()
    });
    // An uninstaller that stopped half-way may have taken the shortcuts along with the program.
    let kept = if program.exists() {
        old_shortcuts::restore(&shortcuts);
        Ok(())
    } else {
        old_shortcuts::keep(&shortcuts)
    };
    removed?;
    let forgotten = forget_program(&program, dawsha_system::ACTION_SCHEME);
    Ok(take_name(&own).and(kept).and(forgotten).err())
}

/// What became of Dawsha 1 when this app looked by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tidied {
    Removed {
        name: String,
        note: Option<String>,
    },
    /// It is open, so the person is asked before it is closed.
    Open(String),
}

/// Removes a Dawsha 1 that is not open. Only the installed copy of this app does that by itself: never a
/// portable one or a build that is being tried.
pub fn tidy() -> Result<Option<Tidied>, String> {
    let Some(name) =
        installed_name().filter(|_| own_folder().is_some_and(|own| is_installed(&own)))
    else {
        return Ok(None);
    };
    if kept_marker().exists() {
        return Ok(None);
    }
    // One that has just started this app's installer is still closing.
    let started = Instant::now();
    loop {
        match remove(&name, false) {
            Ok(note) => return Ok(Some(Tidied::Removed { name, note })),
            Err(why) if why != OPEN => return Err(why),
            Err(_) if started.elapsed() >= CLOSING => {
                return Ok(Some(Tidied::Open(name)));
            }
            Err(_) => std::thread::sleep(PAUSE * 4),
        }
    }
}

fn kept_marker() -> PathBuf {
    dawsha_supervisor::paths::data_dir().join("keep-dawsha-1")
}

/// The person wants both, so they are not asked again. Settings, Import still offers it.
pub fn keep_both() -> Result<(), String> {
    std::fs::write(kept_marker(), "").map_err(|error| format!("The choice was not saved: {error}"))
}

fn is_installed(own: &Path) -> bool {
    read_value(
        Hive::CurrentUser,
        &uninstall_key(OUR_KEY),
        "InstallLocation",
    )
    .is_some_and(|folder| lower(Path::new(&folder)) == lower(own))
}

/// Gives the installed copy the name "Dawsha" in the Start menu and the list of installed apps.
fn take_name(own: &Path) -> Result<(), String> {
    let key = uninstall_key(OUR_KEY);
    if !is_installed(own) || installed_anywhere() {
        return Ok(());
    }
    let programs = std::env::var_os("APPDATA")
        .map(|data| PathBuf::from(data).join(r"Microsoft\Windows\Start Menu\Programs"))
        .ok_or("The Start menu folder is unknown.")?;
    rename_shortcut(&programs)?;
    write_existing_value(&key, "DisplayName", "Dawsha")
}

/// Renames "Dawsha 2" in `programs` to "Dawsha", leaving a shortcut already called that alone.
pub fn rename_shortcut(programs: &Path) -> Result<(), String> {
    let (from, to) = (programs.join("Dawsha 2.lnk"), programs.join("Dawsha.lnk"));
    if !from.is_file() || to.exists() {
        return Ok(());
    }
    std::fs::rename(from, to).map_err(|error| format!("The shortcut was not renamed: {error}"))
}

/// Whether this is the first window after Dawsha 1 updated itself to this app. It answers yes once.
pub fn take_greeting() -> bool {
    own_folder().is_some_and(|folder| std::fs::remove_file(folder.join(GREETING)).is_ok())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_dawsha_1s_own_uninstaller_is_chosen() {
        let root = std::env::temp_dir().join(format!("dawsha-old-app-{}", std::process::id()));
        let (folder, ours) = (root.join("Dawsha"), root.join("DawshaNative"));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&ours).unwrap();
        let uninstaller = folder.join(UNINSTALLER);
        std::fs::write(&uninstaller, "").unwrap();
        std::fs::write(folder.join("other.exe"), "").unwrap();
        std::fs::write(ours.join(UNINSTALLER), "").unwrap();
        let quoted = |path: &Path| format!("\"{}\" /currentuser", path.display());
        let good = Entry {
            display_name: "Dawsha 1.16.6".into(),
            version: "1.16.6".into(),
            publisher: PUBLISHER.into(),
            uninstall: quoted(&uninstaller),
            install_location: Some(folder.display().to_string()),
        };
        let own = [ours.clone()];
        assert_eq!(choose(&good, &own).unwrap().uninstaller, uninstaller);

        let bad = [
            Entry {
                display_name: "Dawsha 2".into(),
                version: "2.0.0".into(),
                ..good.clone()
            },
            Entry {
                publisher: "Someone".into(),
                ..good.clone()
            },
            Entry {
                uninstall: quoted(&folder.join("other.exe")),
                ..good.clone()
            },
            Entry {
                uninstall: uninstaller.display().to_string(),
                ..good.clone()
            },
            Entry {
                uninstall: r#""\\host\share\Uninstall Dawsha.exe""#.into(),
                install_location: None,
                ..good.clone()
            },
            Entry {
                uninstall: quoted(&ours.join(UNINSTALLER)),
                install_location: None,
                ..good.clone()
            },
            Entry {
                install_location: Some(root.display().to_string()),
                ..good.clone()
            },
        ];
        for entry in bad {
            assert!(choose(&entry, &own).is_err(), "{entry:?}");
        }
        assert!(choose(&good, &[folder.join("data")]).is_err());

        let neighbour = [("x.exe".to_string(), Some(ours.join("x.exe")))];
        assert!(in_the_way(&folder, &neighbour, true).is_err());
        let apart = [("x.exe".to_string(), Some(root.join("Other").join("x.exe")))];
        assert!(in_the_way(&folder, &apart, false).is_ok());
        let itself = [(PROGRAM.to_string(), Some(folder.join(PROGRAM)))];
        assert_eq!(in_the_way(&folder, &itself, false), Err(OPEN.to_string()));
        assert!(in_the_way(&folder, &itself, true).is_ok());
        let _ = std::fs::remove_dir_all(root);
    }
}
