//! The tray icon's clicks, turned into window actions (Windows only).

use super::{show_main, Msg};
use iced::window;
use iced::Task;

/// Acts on what the user did with the tray icon: show the main window, toggle the Mini window
/// (as Dawsha 1's tray does) or quit.
#[cfg(windows)]
pub(super) fn tray_actions(main: Option<window::Id>) -> Task<Msg> {
    use crate::tray::TrayAction;
    let tasks: Vec<Task<Msg>> = crate::tray::poll()
        .into_iter()
        .map(|action| match action {
            TrayAction::Show => show_main(main),
            TrayAction::Quit => Task::done(Msg::Quit),
            TrayAction::ToggleMini => Task::done(Msg::ToggleMini),
        })
        .collect();
    Task::batch(tasks)
}
