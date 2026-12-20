//! The per-user Windows startup registry: the Run entry that starts the app, and the Task Manager approval flag.

#[cfg(windows)]
use std::io::ErrorKind;

/// Run key that holds the command line started at sign-in.
pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Key that records whether Task Manager and Windows Settings have turned the entry off.
pub const APPROVAL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Access to the two startup values. The real implementation is `WindowsRegistry`; tests use a fake.
pub trait StartupRegistry {
    /// The command line stored under `name` in the Run key, if there is one.
    fn run_command(&self, name: &str) -> Result<Option<String>, String>;
    /// Stores the command line under `name`, or removes the entry when `command` is None.
    fn set_run_command(&self, name: &str, command: Option<&str>) -> Result<(), String>;
    /// The raw approval bytes for `name`, or None when Windows has never recorded a choice.
    fn approval(&self, name: &str) -> Result<Option<Vec<u8>>, String>;
    /// Replaces the raw approval bytes for `name`.
    fn set_approval(&self, name: &str, bytes: &[u8]) -> Result<(), String>;
}

/// The current user's startup registry, read and written through the Windows registry API.
#[cfg(windows)]
pub struct WindowsRegistry;

#[cfg(windows)]
const READ_FAILED: &str = "Windows startup settings could not be read.";
#[cfg(windows)]
const WRITE_FAILED: &str = "Windows startup settings could not be updated.";

#[cfg(windows)]
impl StartupRegistry for WindowsRegistry {
    fn run_command(&self, name: &str) -> Result<Option<String>, String> {
        let Some(key) = open_for_read(RUN_KEY)? else {
            return Ok(None);
        };
        match key.get_value::<String, _>(name) {
            Ok(command) => Ok(Some(command)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(READ_FAILED.into()),
        }
    }

    fn set_run_command(&self, name: &str, command: Option<&str>) -> Result<(), String> {
        let key = create(RUN_KEY)?;
        match command {
            Some(command) => key
                .set_value(name, &command)
                .map_err(|_| WRITE_FAILED.into()),
            None => match key.delete_value(name) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(WRITE_FAILED.into()),
                _ => Ok(()),
            },
        }
    }

    fn approval(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(key) = open_for_read(APPROVAL_KEY)? else {
            return Ok(None);
        };
        match key.get_raw_value(name) {
            Ok(value) => Ok(Some(value.bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(READ_FAILED.into()),
        }
    }

    fn set_approval(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let key = create(APPROVAL_KEY)?;
        let value = winreg::RegValue {
            bytes: bytes.to_vec(),
            vtype: winreg::enums::RegType::REG_BINARY,
        };
        key.set_raw_value(name, &value)
            .map_err(|_| WRITE_FAILED.into())
    }
}

#[cfg(windows)]
fn open_for_read(path: &str) -> Result<Option<winreg::RegKey>, String> {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    match hkcu.open_subkey(path) {
        Ok(key) => Ok(Some(key)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(_) => Err(READ_FAILED.into()),
    }
}

#[cfg(windows)]
fn create(path: &str) -> Result<winreg::RegKey, String> {
    let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
    hkcu.create_subkey(path)
        .map(|(key, _)| key)
        .map_err(|_| WRITE_FAILED.into())
}
