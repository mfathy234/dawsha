//! Session supervisor for Dawsha.
//! It owns the PTYs and terminal screens, so a window can close and reconnect while the shells and
//! agents keep running.

mod echo;
pub mod folder_checks;
pub mod pane_env;
pub mod paths;
pub mod recording;
pub mod script_folder;
pub mod server;
pub mod session;
pub mod shell_integration;
