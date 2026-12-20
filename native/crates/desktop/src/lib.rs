//! The native Dawsha window: state, drawing and the pieces they use.
pub mod app;
pub mod bridge;
pub mod input;
pub mod layout;
pub mod link;
pub mod paint;
pub mod pane;
pub mod recent;
pub mod selection;
pub mod settings;
pub mod theme;
#[cfg(windows)]
pub mod tray;
pub mod updates;
pub mod view;
pub mod xterm;
