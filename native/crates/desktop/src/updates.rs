//! Update state management for the desktop application window and settings.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
    Installed,
    Portable,
    Dev,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    Available,
    Downloading,
    Ready,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UpdateState {
    pub mode: UpdateMode,
    pub status: UpdateStatus,
    pub current_version: String,
    pub version: Option<String>,
    pub percent: f32,
    pub error: Option<String>,
    pub checked_at: Option<u64>,
    pub dismissed: bool,
}

impl UpdateState {
    /// Creates a new update state with default values.
    pub fn new(current_version: &str, mode: UpdateMode) -> Self {
        Self {
            mode,
            status: UpdateStatus::Idle,
            current_version: current_version.to_string(),
            version: None,
            percent: 0.0,
            error: None,
            checked_at: None,
            dismissed: false,
        }
    }
}

/// Detects the update mode based on environment flags and directory presence.
pub fn detect_mode(packaged: bool, portable_dir: Option<&str>, fake: bool) -> UpdateMode {
    if let Some(dir) = portable_dir {
        if !dir.is_empty() {
            return UpdateMode::Portable;
        }
    }
    if !packaged && !fake {
        return UpdateMode::Dev;
    }
    UpdateMode::Installed
}

/// Detects a Mac bundle and whether it can update in place.
#[cfg(target_os = "macos")]
pub fn mac_mode(exe: &std::path::Path, writable: bool) -> UpdateMode {
    let Some(bundle) = exe
        .parent()
        .and_then(|path| path.parent())
        .and_then(|path| path.parent())
    else {
        return UpdateMode::Dev;
    };
    if exe.parent().and_then(|path| path.file_name()) != Some(std::ffi::OsStr::new("MacOS"))
        || exe
            .parent()
            .and_then(|path| path.parent())
            .and_then(|path| path.file_name())
            != Some(std::ffi::OsStr::new("Contents"))
        || bundle.extension() != Some(std::ffi::OsStr::new("app"))
        || exe.components().any(|part| part.as_os_str() == "target")
    {
        return UpdateMode::Dev;
    }
    if !writable
        || exe
            .components()
            .any(|part| part.as_os_str() == "AppTranslocation")
    {
        UpdateMode::Portable
    } else {
        UpdateMode::Installed
    }
}

/// Determines if the update pill should be displayed in the top bar.
pub fn show_pill(s: &UpdateState) -> bool {
    match s.mode {
        UpdateMode::Dev => false,
        _ => match s.status {
            UpdateStatus::Downloading => true,
            UpdateStatus::Error | UpdateStatus::Available | UpdateStatus::Ready => !s.dismissed,
            _ => false,
        },
    }
}

/// Returns the label text for the update pill.
pub fn pill_label(s: &UpdateState) -> String {
    let v = s.version.as_deref().unwrap_or("");
    match s.status {
        UpdateStatus::Downloading => format!("Downloading {v} {:.0}%", s.percent.round()),
        UpdateStatus::Ready => "Restart to update".to_string(),
        UpdateStatus::Error => "Update failed".to_string(),
        _ => format!("Update {v}"),
    }
}

/// Formats a timestamp into a human-readable relative time string.
pub fn format_ago(from: u64, now: u64) -> String {
    let minutes = now.saturating_sub(from) / 60_000;
    if minutes < 1 {
        "just now".to_string()
    } else if minutes < 60 {
        if minutes == 1 {
            "1 minute ago".to_string()
        } else {
            format!("{} minutes ago", minutes)
        }
    } else {
        let hours = minutes / 60;
        if hours < 24 {
            if hours == 1 {
                "1 hour ago".to_string()
            } else {
                format!("{} hours ago", hours)
            }
        } else {
            let days = hours / 24;
            if days == 1 {
                "1 day ago".to_string()
            } else {
                format!("{} days ago", days)
            }
        }
    }
}

/// Returns the status line string for the settings window.
pub fn status_line(s: &UpdateState, now: u64) -> String {
    let p = format!("Dawsha {}", s.current_version);
    let rest = match s.mode {
        UpdateMode::Dev => "development build: updates are off".to_string(),
        UpdateMode::Portable => match s.status {
            UpdateStatus::Checking => "checking for updates…".to_string(),
            UpdateStatus::Available => format!(
                "{} is available: download the new zip",
                s.version.as_deref().unwrap_or("")
            ),
            _ => "portable build: updates from GitHub".to_string(),
        },
        _ => match s.status {
            UpdateStatus::Checking => "checking for updates…".to_string(),
            UpdateStatus::Available => "update available".to_string(),
            UpdateStatus::Downloading => {
                format!("downloading {}", s.version.as_deref().unwrap_or(""))
            }
            UpdateStatus::Ready => "update ready, restart to install".to_string(),
            UpdateStatus::Error => "update failed".to_string(),
            UpdateStatus::Idle => {
                if let Some(t) = s.checked_at {
                    format!("up to date · checked {}", format_ago(t, now))
                } else {
                    "not checked yet".to_string()
                }
            }
        },
    };
    format!("{p} · {rest}")
}

/// Formats a raw error message into a friendly user-facing message and detail.
pub fn friendly_error(error: Option<&str>) -> (String, Option<String>) {
    let raw = error.map(|e| e.trim()).unwrap_or("");
    if raw.is_empty() {
        return ("The update could not be completed.".to_string(), None);
    }

    let first_line = raw.lines().next().map(|l| l.trim()).unwrap_or("");
    let first: String = first_line.chars().take(160).collect();

    let lower = raw.to_lowercase();
    let network_errors = [
        "net::err_",
        "enotfound",
        "etimedout",
        "econnreset",
        "econnrefused",
        "econnaborted",
        "eai_again",
        "ehostunreach",
        "enetunreach",
        "enetdown",
        "epipe",
        "socket hang up",
        "getaddrinfo",
        "network error",
        "network request failed",
        "timed out",
    ];

    let is_network = network_errors.iter().any(|&err| lower.contains(err));

    if is_network {
        (
            "Couldn't reach GitHub. Check your connection and try again.".to_string(),
            Some(first),
        )
    } else {
        (first, None)
    }
}
