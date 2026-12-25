//! A stand-in for the pane beside the terminals; the pane's own branch replaces this file.

use crate::app::{App, Msg};
use iced::Task;

/// Where the database pane sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beside {
    pub width: f32,
    pub left: bool,
    pub large: bool,
}

/// Shows the pane beside the terminals.
pub(crate) fn open(app: &mut App, _focus: bool) -> Task<Msg> {
    app.db_beside.get_or_insert(Beside {
        width: 420.0,
        left: false,
        large: false,
    });
    Task::none()
}

/// Whether the pane is on screen now.
pub(crate) fn shown(app: &App) -> bool {
    app.db_beside.is_some()
}
