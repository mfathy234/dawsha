//! Validates web links and opens them with the operating system's default browser.

use std::process::Command;

/// Whether a value is an absolute HTTP or HTTPS URL with a non-empty host.
pub fn is_web_url(value: &str) -> bool {
    if value.len() > 2048
        || value.chars().any(char::is_control)
        || value.chars().any(char::is_whitespace)
    {
        return false;
    }
    let Some((scheme, rest)) = value.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.starts_with('.') && !authority.contains('@')
}

/// Opens a validated HTTP or HTTPS link in the system browser.
pub fn open_web_url(value: &str) -> Result<(), String> {
    open_with(value, |url| {
        command_for(url)
            .spawn()
            .map(|_| ())
            .map_err(|_| "The link could not be opened in the browser.".into())
    })
}

/// Sends a browser open request through an injectable operation for window tests.
pub fn open_with(value: &str, open: impl FnOnce(&str) -> Result<(), String>) -> Result<(), String> {
    if !is_web_url(value) {
        return Err("Only HTTP and HTTPS links can be opened in the browser.".into());
    }
    open(value)
}

fn command_for(value: &str) -> Command {
    #[cfg(windows)]
    {
        let mut command = Command::new("rundll32");
        command.args(["url.dll,FileProtocolHandler", value]);
        command
    }
    #[cfg(target_os = "macos")]
    {
        let mut command = Command::new("open");
        command.arg(value);
        command
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut command = Command::new("xdg-open");
        command.arg(value);
        command
    }
}
