//! Debugging for Dawsha: the Debug Adapter Protocol client, run configurations, breakpoints,
//! debug sessions and the debugger toolchain (src/main/debug and src/main/toolchain in Electron).

pub mod breakpoints;
pub mod build_lane;
pub mod config_detect;
pub mod config_file;
mod config_scan;
mod config_sources;
pub mod configs;
pub mod dap;
pub mod launch;
pub mod model;
pub mod permission;
pub mod protocol;
pub mod run_parsers;
pub mod run_service;
pub mod selected;
pub mod session;
pub mod sessions;
pub mod store_file;
pub mod test_config;
pub mod toolchain;
pub mod trust;
pub mod values;

pub use dawsha_services::ServiceError;

/// Result type of the debug services: the error message is a sentence the user can read.
pub type DebugResult<T> = Result<T, ServiceError>;

/// Builds a user-readable error.
pub fn fail<T>(message: impl Into<String>) -> DebugResult<T> {
    Err(ServiceError::new(message))
}
