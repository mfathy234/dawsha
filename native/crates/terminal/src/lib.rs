//! Terminal screen for Dawsha.
//! Parsing, wrapping, reflow and character widths come from `alacritty_terminal`; this crate turns
//! its grid into plain lines, a cursor and `dawsha_core::snapshot::Snapshot` values.

pub mod bidi;
pub mod images;
pub mod keys;
pub mod mouse;
pub mod osc;
pub mod screen;
