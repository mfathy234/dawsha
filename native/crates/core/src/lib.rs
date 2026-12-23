//! Portable session logic for the native Dawsha prototype (see docs/plans/2026-12-15-native-rust-port.md).
//! Standard library only, so it builds and tests on every platform without a UI toolkit.

pub mod conn;
pub mod diff;
pub mod dirty;
pub mod frame;
pub mod handshake;
pub mod ids;
pub mod local_path;
pub mod message;
pub mod pane_token;
pub mod portable;
pub mod queue;
pub mod recording;
pub mod scrollback;
pub mod seq;
pub mod snapshot;
pub mod style;
pub mod wire;
