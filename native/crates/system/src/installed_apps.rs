//! The registry's list of installed programs. Every call names the key it reads or writes.

/// Where each installed program has its own key, under either root.
pub const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

#[cfg(windows)]
fn root(hive: Hive) -> winreg::RegKey {
    winreg::RegKey::predef(match hive {
        Hive::CurrentUser => winreg::enums::HKEY_CURRENT_USER,
        Hive::LocalMachine => winreg::enums::HKEY_LOCAL_MACHINE,
    })
}

/// A text value of a key; `None` when the key or the value is not there or cannot be read.
pub fn read_value(hive: Hive, key: &str, name: &str) -> Option<String> {
    #[cfg(windows)]
    {
        root(hive).open_subkey(key).ok()?.get_value(name).ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, key, name);
        None
    }
}

/// Changes a text value of the user's own key. A key that is not there is not made.
pub fn write_existing_value(key: &str, name: &str, value: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        root(Hive::CurrentUser)
            .open_subkey_with_flags(key, winreg::enums::KEY_SET_VALUE)
            .and_then(|key| key.set_value(name, &value))
            .map_err(|error| format!("The registry could not be written: {error}"))
    }
    #[cfg(not(windows))]
    {
        let _ = (key, name, value);
        Err("There is no registry here.".into())
    }
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Takes away what an uninstalled `program` left with Windows for this user: its start at sign-in and its `scheme`
/// links. Entries that open anything else stay.
#[cfg(windows)]
pub fn forget_program(program: &std::path::Path, scheme: &str) -> Result<(), String> {
    forget_under(
        &winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER),
        program,
        scheme,
    )
}

#[cfg(not(windows))]
pub fn forget_program(_: &std::path::Path, _: &str) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn forget_under(
    user: &winreg::RegKey,
    program: &std::path::Path,
    scheme: &str,
) -> Result<(), String> {
    use winreg::enums::{KEY_READ, KEY_SET_VALUE};
    let failed = |error: std::io::Error| format!("A leftover of Dawsha 1 stayed: {error}");
    let opens = |command: &str| {
        let command = command.trim_start();
        let named = match command.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => Some(command),
        };
        let own = program.to_string_lossy().to_lowercase();
        named.is_some_and(|named| {
            let named = named.to_lowercase();
            named == own || (!command.starts_with('"') && named.starts_with(&format!("{own} ")))
        })
    };
    if let Ok(run) = user.open_subkey_with_flags(RUN_KEY, KEY_READ | KEY_SET_VALUE) {
        let names: Vec<String> = run
            .enum_values()
            .flatten()
            .map(|(name, _)| name)
            .filter(|name| {
                run.get_value::<String, _>(name)
                    .is_ok_and(|command| opens(&command))
            })
            .collect();
        let approved = user.open_subkey_with_flags(APPROVED_KEY, KEY_SET_VALUE);
        for name in names {
            run.delete_value(&name).map_err(failed)?;
            if let Ok(approved) = &approved {
                // Windows only writes one once Task Manager was used.
                let _ = approved.delete_value(&name);
            }
        }
    }
    let class = format!(r"Software\Classes\{scheme}");
    let command = user
        .open_subkey(format!(r"{class}\shell\open\command"))
        .and_then(|key| key.get_value::<String, _>(""));
    if command.is_ok_and(|command| opens(&command)) {
        user.delete_subkey_all(&class).map_err(failed)?;
    }
    Ok(())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_the_removed_programs_entries_are_forgotten() {
        let user = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let name = format!(r"Software\DawshaTest-{}", std::process::id());
        let (root, _) = user.create_subkey(&name).unwrap();
        let (run, _) = root.create_subkey(RUN_KEY).unwrap();
        run.set_value("old", &r#""C:\Apps\Dawsha\Dawsha.exe" --hidden"#)
            .unwrap();
        run.set_value("bare", &r"C:\apps\dawsha\dawsha.exe")
            .unwrap();
        run.set_value("other", &r#""C:\Apps\Dawsha\Dawsha.exe.other.exe""#)
            .unwrap();
        for (scheme, command) in [
            ("one", r#""C:\Apps\Dawsha\Dawsha.exe" "%1""#),
            ("two", r#""C:\Apps\Two\two.exe" "%1""#),
        ] {
            let key = format!(r"Software\Classes\{scheme}\shell\open\command");
            root.create_subkey(key)
                .unwrap()
                .0
                .set_value("", &command)
                .unwrap();
        }
        let program = std::path::Path::new(r"C:\Apps\Dawsha\Dawsha.exe");
        forget_under(&root, program, "one").unwrap();
        forget_under(&root, program, "two").unwrap();
        let left: Vec<String> = run.enum_values().flatten().map(|(name, _)| name).collect();
        let classes = root.open_subkey(r"Software\Classes").unwrap();
        let schemes: Vec<String> = classes.enum_keys().flatten().collect();
        user.delete_subkey_all(&name).unwrap();
        assert_eq!(left, ["other"]);
        assert_eq!(schemes, ["two"]);
    }
}
