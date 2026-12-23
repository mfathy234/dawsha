//! One folder on or off the current user's PATH, leaving every other entry as it was.

/// Access to the user's PATH value. The real implementation is `WindowsUserPath`; tests use a fake.
pub trait UserPath {
    /// The stored value, unexpanded; empty when there is none.
    fn read(&self) -> Result<String, String>;
    /// Replaces the stored value.
    fn write(&self, value: &str) -> Result<(), String>;
}

fn same(entry: &str, folder: &str) -> bool {
    let plain = |text: &str| text.trim().trim_end_matches('\\').to_lowercase();
    plain(entry) == plain(folder)
}

/// Whether `folder` is one of the entries.
pub fn path_has(value: &str, folder: &str) -> bool {
    value.split(';').any(|entry| same(entry, folder))
}

/// The value with `folder` as its last entry, unless it is already there.
pub fn path_with(value: &str, folder: &str) -> String {
    if path_has(value, folder) {
        value.to_string()
    } else if value.is_empty() || value.ends_with(';') {
        format!("{value}{folder}")
    } else {
        format!("{value};{folder}")
    }
}

/// The value without `folder`.
pub fn path_without(value: &str, folder: &str) -> String {
    value
        .split(';')
        .filter(|entry| !same(entry, folder))
        .collect::<Vec<_>>()
        .join(";")
}

/// Puts `folder` on PATH or takes it off, and reports whether it is there now. A value that cannot
/// be read is never written over.
pub fn set_on_path(store: &dyn UserPath, folder: &str, on: bool) -> Result<bool, String> {
    let current = store.read()?;
    let next = if on {
        path_with(&current, folder)
    } else {
        path_without(&current, folder)
    };
    if next != current {
        store.write(&next)?;
    }
    Ok(path_has(&next, folder))
}

/// `HKCU\Environment\Path`.
#[cfg(windows)]
pub struct WindowsUserPath;

#[cfg(windows)]
impl UserPath for WindowsUserPath {
    fn read(&self) -> Result<String, String> {
        match environment()?.get_value::<String, _>("Path") {
            Ok(value) => Ok(value),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Err(_) => Err("Your PATH could not be read, so it was not changed.".into()),
        }
    }

    fn write(&self, value: &str) -> Result<(), String> {
        let bytes = value
            .encode_utf16()
            .chain(std::iter::once(0))
            .flat_map(u16::to_le_bytes)
            .collect();
        let value = winreg::RegValue {
            bytes,
            vtype: winreg::enums::RegType::REG_EXPAND_SZ,
        };
        environment()?
            .set_raw_value("Path", &value)
            .map_err(|_| "Your PATH could not be changed.".into())
    }
}

#[cfg(windows)]
fn environment() -> Result<winreg::RegKey, String> {
    winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
        .create_subkey("Environment")
        .map(|(key, _)| key)
        .map_err(|_| "Your PATH could not be opened.".into())
}
