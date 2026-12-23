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
