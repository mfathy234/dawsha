//! Portable session logic for the native Dawsha prototype (see docs/plans/2026-12-15-native-rust-port.md).
//! Standard library only, so it builds and tests on every platform without a UI toolkit.

pub mod dirty;
pub mod frame;
pub mod queue;
pub mod scrollback;
pub mod seq;
