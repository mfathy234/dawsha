//! The two windows: the main window's focus and size, and the Mini window opened, placed, remembered
//! and closed. The Mini window's place is saved in the settings as the user moves or resizes it.

use super::missions::close_engine;
use super::panes::resize_all;
use super::{prefs::change_settings, App, Msg};
use crate::mini;
use crate::settings::MiniBounds;
use crate::ui::motion::{set_reduced, system_reduced_motion};
use iced::window;
use iced::{Point, Task};

/// Opens the Mini window if it is closed, and closes it if it is open.
pub(super) fn toggle_mini(app: &mut App) -> Task<Msg> {
    match app.mini_window.take() {
        Some(id) => {
            set_mini_checked(false);
            window::close(id)
        }
        None => open_mini(app),
    }
}

fn open_mini(app: &mut App) -> Task<Msg> {
    let (id, open) = window::open(mini::window_settings(app.settings.mini_bounds));
    app.mini_window = Some(id);
    set_mini_checked(true);
    open.discard()
}

/// Brings the main window back from hidden or minimized and focuses it.
pub fn show_main(main: Option<window::Id>) -> Task<Msg> {
    match main {
        Some(id) => Task::batch([
            window::set_mode(id, window::Mode::Windowed),
            window::minimize(id, false),
            window::gain_focus(id),
        ]),
        None => Task::none(),
    }
}

/// A window event. Closing the main window quits, as Electron does, even while the Mini window is
/// open; the main window's size is kept; the Mini window's place is saved or it is forgotten when
/// closed.
pub(super) fn window_event(app: &mut App, id: window::Id, event: window::Event) -> Task<Msg> {
    if Some(id) == app.mini_window {
        return mini_event(app, id, event);
    }
    if Some(id) != app.main_window {
        return Task::none();
    }
    match event {
        window::Event::CloseRequested => quit(app),
        // Notifications are shown only while the main window is not focused.
        window::Event::Focused => {
            app.window_focused = true;
            if app.remote_access_enabled {
                if let Some(sender) = &app.remote_command_sender {
                    if sender
                        .send(crate::remote_service::RemoteCommand::CheckHealth)
                        .is_err()
                    {
                        app.remote_status = "The remote access service is unavailable.".to_owned();
                    }
                }
            }
            set_reduced(system_reduced_motion());
            Task::none()
        }
        window::Event::Unfocused => {
            app.window_focused = false;
            Task::none()
        }
        window::Event::Resized(size) => {
            app.window = size;
            resize_all(app);
            Task::none()
        }
        _ => Task::none(),
    }
}

/// Stops the Missions engine before the app exits.
pub(super) fn quit(app: &App) -> Task<Msg> {
    app.services.runtime.stop_container_log();
    close_engine(app);
    if let Some(sender) = &app.remote_command_sender {
        let _ = sender.send(crate::remote_service::RemoteCommand::Shutdown);
    }
    iced::exit()
}

fn mini_event(app: &mut App, id: window::Id, event: window::Event) -> Task<Msg> {
    match event {
        window::Event::Moved(Point { x, y }) => remember(app, |b| MiniBounds { x, y, ..b }),
        window::Event::Resized(size) => remember(app, |b| MiniBounds {
            width: size.width,
            height: size.height,
            ..b
        }),
        window::Event::CloseRequested => {
            app.mini_window = None;
            set_mini_checked(false);
            window::close(id)
        }
        window::Event::Closed => {
            app.mini_window = None;
            set_mini_checked(false);
            Task::none()
        }
        _ => Task::none(),
    }
}

fn remember(app: &mut App, change: impl FnOnce(MiniBounds) -> MiniBounds) -> Task<Msg> {
    let current = app
        .settings
        .mini_bounds
        .unwrap_or_else(|| mini::bounds_of(Point::ORIGIN, mini::DEFAULT_SIZE));
    change_settings(app, |s| s.mini_bounds = Some(change(current)));
    Task::none()
}

#[cfg(windows)]
fn set_mini_checked(open: bool) {
    crate::tray::set_mini_checked(open);
}

#[cfg(not(windows))]
fn set_mini_checked(_open: bool) {}
