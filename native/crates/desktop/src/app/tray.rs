//! The tray icon's clicks, turned into window actions (Windows only).

use super::Msg;
use iced::Task;

/// Acts on what the user did with the tray icon: show and focus the window, or quit.
#[cfg(windows)]
pub(super) fn tray_actions() -> Task<Msg> {
    use crate::tray::TrayAction;
    let tasks: Vec<Task<Msg>> = crate::tray::poll()
        .into_iter()
        .map(|action| match action {
            TrayAction::Show => iced::window::latest().then(|id| match id {
                Some(id) => Task::batch([
                    iced::window::set_mode(id, iced::window::Mode::Windowed),
                    iced::window::minimize(id, false),
                    iced::window::gain_focus(id),
                ]),
                None => Task::none(),
            }),
            TrayAction::Quit => iced::exit(),
            TrayAction::ToggleMini => Task::none(),
        })
        .collect();
    Task::batch(tasks)
}
