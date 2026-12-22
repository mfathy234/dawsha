//! Build and runtime details shown in Settings.

/// Identifying details for this Dawsha Native build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    /// The application name shown in Settings.
    pub name: &'static str,
    /// The Cargo package version.
    pub version: &'static str,
    /// The operating system target.
    pub platform: &'static str,
    /// The processor target.
    pub architecture: &'static str,
}

/// Returns the build details for the current window.
pub fn app_info() -> AppInfo {
    AppInfo {
        name: "Dawsha Native",
        version: env!("CARGO_PKG_VERSION"),
        platform: std::env::consts::OS,
        architecture: std::env::consts::ARCH,
    }
}
