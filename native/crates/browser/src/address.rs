//! Which addresses the browser pane may load, ported from the desktop app's three expressions.

use regex::Regex;
use std::sync::LazyLock;
use url::Url;

/// Maximum typed address length in UTF-16 units.
pub const MAX_URL_LENGTH: usize = 2048;

static SCHEME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)^[a-z][a-z0-9+.-]*://").ok());
static OTHER_SCHEME: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^(javascript|data|file|about|blob|mailto|view-source|chrome|devtools|ftp|ws|wss|vbscript|filesystem|intent|tel|sms):").ok()
});
static HOST_PORT: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:localhost|[A-Za-z0-9_.-]+|\[[0-9a-f:]+\]):[0-9]{1,5}(?:[/?#]|$)").ok()
});
static LOCAL_HOST: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:localhost|127\.[0-9]+\.[0-9]+\.[0-9]+|\[::1\]|10\.[0-9]+\.[0-9]+\.[0-9]+|192\.168\.[0-9]+\.[0-9]+|[A-Za-z0-9_-]+\.local)(?::[0-9]+)?(?:[/?#]|$)").ok()
});

fn matches(expression: &LazyLock<Option<Regex>>, value: &str) -> bool {
    expression
        .as_ref()
        .is_some_and(|expression| expression.is_match(value))
}

/// Turns an address bar value into a full http or https address, or the reason it is refused.
pub fn parse_browser_address(input: &str) -> Result<String, String> {
    let typed = input.trim();
    if typed.is_empty() {
        return Err("Type an address.".to_string());
    }
    if typed.encode_utf16().count() > MAX_URL_LENGTH {
        return Err("That address is too long.".to_string());
    }
    if typed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Addresses cannot contain spaces.".to_string());
    }
    let has_scheme =
        matches(&SCHEME, typed) || (matches(&OTHER_SCHEME, typed) && !matches(&HOST_PORT, typed));
    let candidate = if has_scheme {
        typed.to_string()
    } else if matches(&LOCAL_HOST, typed) {
        format!("http://{typed}")
    } else {
        format!("https://{typed}")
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

/// Whether a value is an http or https address without a user name or password.
pub fn is_web_url(value: &str) -> bool {
    Url::parse(value).is_ok_and(|url| {
        (url.scheme() == "http" || url.scheme() == "https")
            && url.host_str().is_some_and(|host| !host.is_empty())
            && url.username().is_empty()
            && url.password().is_none()
    })
}

/// What a page or a frame may navigate to: the web, the blank start page, and in a frame its own inline document.
pub fn navigation_allowed(value: &str, in_frame: bool) -> bool {
    is_web_url(value) || value == "about:blank" || (in_frame && value == "about:srcdoc")
}
