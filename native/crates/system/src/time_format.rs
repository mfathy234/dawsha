//! The short time format Windows is set to, such as "HH:mm" or "h:mm tt".

/// The user's short time format, or None where it cannot be read.
pub fn short_time_format() -> Option<String> {
    #[cfg(windows)]
    {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey("Control Panel\\International")
            .ok()?
            .get_value("sShortTime")
            .ok()
    }
    #[cfg(not(windows))]
    {
        None
    }
}
