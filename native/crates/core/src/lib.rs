//! Portable session logic for Dawsha.
//! Standard library only, so it builds and tests on every platform without a UI toolkit.

pub mod conn;
pub mod diff;
pub mod dirty;
pub mod frame;
pub mod handshake;
pub mod ids;
pub mod local_path;
#[cfg(target_os = "macos")]
pub mod local_socket;
#[cfg(target_os = "macos")]
pub mod mac_env;
pub mod message;
pub mod pane_token;
pub mod portable;
pub mod queue;
pub mod recording;
pub mod scrollback;
pub mod seq;
pub mod snapshot;
pub mod socket_name;
pub mod style;
pub mod wire;
