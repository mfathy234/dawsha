//! Safe raw-window-handle forwarding for Wry's child builder.

use iced::window;
use iced::window::raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

/// Forwards iced's event-loop window handle without storing or moving it.
pub(super) struct Handle<'a>(&'a dyn window::Window);

impl<'a> Handle<'a> {
    /// Wraps the borrowed window for one event-loop callback.
    pub(super) fn new(window: &'a dyn window::Window) -> Self {
        Self(window)
    }
}

impl HasWindowHandle for Handle<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for Handle<'_> {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.display_handle()
    }
}
