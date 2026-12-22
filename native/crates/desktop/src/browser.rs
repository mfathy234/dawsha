//! Address policy shared by the native browser pane and its tests.

use std::path::{Path, PathBuf};
use url::Url;

/// Maximum typed address length, matching the Electron browser pane.
pub const MAX_URL_LENGTH: usize = 2048;
/// Maximum number of console errors retained by the browser pane.
pub const MAX_CONSOLE_ERRORS: usize = 50;

const OTHER_SCHEMES: &[&str] = &[
    "javascript",
    "data",
    "file",
    "about",
    "blob",
    "mailto",
    "view-source",
    "chrome",
    "devtools",
    "ftp",
    "ws",
    "wss",
    "vbscript",
    "filesystem",
    "intent",
    "tel",
    "sms",
];

/// Turns an address bar value into a canonical HTTP or HTTPS URL, or a readable refusal.
pub fn parse_browser_address(input: &str) -> Result<String, String> {
    let typed = input.trim();
    if typed.is_empty() {
        return Err("Type an address.".to_string());
    }
    if typed.encode_utf16().count() > MAX_URL_LENGTH {
        return Err("That address is too long.".to_string());
    }
    if typed
        .chars()
        .any(|character| character.is_ascii_control() || character.is_whitespace())
    {
        return Err("Addresses cannot contain spaces.".to_string());
    }

    let has_scheme = typed.contains("://") || has_refused_scheme(typed);
    let candidate = if has_scheme {
        typed.to_string()
    } else {
        let scheme = if is_local_host_port(typed) {
            "http"
        } else {
            "https"
        };
        format!("{scheme}://{typed}")
    };
    let url = Url::parse(&candidate).map_err(|_| "That is not a valid address.".to_string())?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err("Only http and https addresses can be opened.".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Addresses with a user name or password are not opened.".to_string());
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("That address has no host.".to_string());
    }
    Ok(url.into())
}

/// Returns whether a URL is an HTTP or HTTPS address without embedded credentials.
pub fn is_web_url(value: &str) -> bool {
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    (url.scheme() == "http" || url.scheme() == "https")
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none()
}

/// Returns the isolated WebView2 profile folder inside Dawsha's native data folder.
pub fn browser_profile_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("dawsha-browser")
}

/// Records an error line using Electron's 500 character limit and 50 line rolling window.
pub fn record_console_error(errors: &mut Vec<String>, line: &str) {
    let clipped: String = line.chars().take(500).collect();
    errors.push(clipped);
    if errors.len() > MAX_CONSOLE_ERRORS {
        let excess = errors.len() - MAX_CONSOLE_ERRORS;
        errors.drain(..excess);
    }
}

/// Validates a browser child-window rectangle against Electron's finite coordinate limits.
pub fn valid_browser_bounds(bounds: BrowserBounds) -> bool {
    [bounds.x, bounds.y, bounds.width, bounds.height]
        .iter()
        .all(|value| value.is_finite() && value.abs() < 100_000.0)
}

/// A viewport rectangle in logical window coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrowserBounds {
    /// Left offset.
    pub x: f64,
    /// Top offset.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

fn has_refused_scheme(value: &str) -> bool {
    let Some((scheme, rest)) = value.split_once(':') else {
        return false;
    };
    OTHER_SCHEMES
        .iter()
        .any(|candidate| scheme.eq_ignore_ascii_case(candidate))
        && !looks_like_host_port(value)
        && !rest.starts_with("//")
}

fn is_local_host_port(value: &str) -> bool {
    let Some(host) = value.split(['/', '?', '#']).next() else {
        return false;
    };
    if host.starts_with('[') {
        return host
            .strip_prefix("[::1]")
            .is_some_and(|tail| tail.is_empty() || valid_port_tail(tail));
    }
    let name = match host.rsplit_once(':') {
        Some((name, port))
            if !port.is_empty() && port.chars().all(|digit| digit.is_ascii_digit()) =>
        {
            name
        }
        _ => host,
    };
    name.eq_ignore_ascii_case("localhost")
        || is_ipv4_in_range(name, "127.")
        || is_ipv4_in_range(name, "10.")
        || is_private_192(name)
        || (name.ends_with(".local") && !name.is_empty())
}

fn valid_port_tail(tail: &str) -> bool {
    tail.strip_prefix(':')
        .is_some_and(|port| !port.is_empty() && port.chars().all(|digit| digit.is_ascii_digit()))
}

fn looks_like_host_port(value: &str) -> bool {
    let Some((host, port)) = value.split_once(':') else {
        return false;
    };
    !host.is_empty() && port.chars().take_while(char::is_ascii_digit).count() > 0
}

fn is_ipv4_in_range(host: &str, prefix: &str) -> bool {
    let Some(suffix) = host.strip_prefix(prefix) else {
        return false;
    };
    let parts: Vec<&str> = suffix.split('.').collect();
    parts.len() == 3 && parts.iter().all(|part| is_decimal_octet(part))
}

fn is_private_192(host: &str) -> bool {
    let Some(suffix) = host.strip_prefix("192.168.") else {
        return false;
    };
    let parts: Vec<&str> = suffix.split('.').collect();
    parts.len() == 2 && parts.iter().all(|part| is_decimal_octet(part))
}

fn is_decimal_octet(value: &str) -> bool {
    !value.is_empty() && value.chars().all(|digit| digit.is_ascii_digit())
}
