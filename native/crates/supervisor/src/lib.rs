//! Session supervisor for the native Dawsha prototype (docs/plans/2026-12-15-native-rust-port.md).
//! It owns the PTYs and terminal screens, so a window can close and reconnect while the shells and
//! agents keep running.

pub mod folder_checks;
pub mod pane_env;
pub mod paths;
pub mod recording;
pub mod script_folder;
pub mod server;
pub mod session;
pub mod shell_integration;
