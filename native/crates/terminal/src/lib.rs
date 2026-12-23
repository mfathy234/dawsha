//! Terminal screen for the native Dawsha prototype (docs/plans/2026-12-15-native-rust-port.md).
//! Parsing, wrapping, reflow and character widths come from `alacritty_terminal`; this crate turns
//! its grid into plain lines, a cursor and `dawsha_core::snapshot::Snapshot` values.

pub mod bidi;
pub mod images;
pub mod keys;
pub mod osc;
pub mod screen;
