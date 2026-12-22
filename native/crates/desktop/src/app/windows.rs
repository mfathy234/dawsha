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
        window::Event::FileHovered(path) => {
            if app.drop_gesture_done {
                app.dropped_file_count = 0;
                app.drop_gesture_done = false;
                app.dropped_hover_paths.clear();
            }
            if !app.dropped_hover_paths.contains(&path) {
                app.dropped_hover_paths.push(path);
            }
            Task::none()
        }
        window::Event::FileDropped(path) => {
            if app.drop_gesture_done || app.dropped_file_count >= 20 {
                return Task::none();
            }
            let mut paths = std::mem::take(&mut app.dropped_hover_paths);
            if paths.is_empty() {
                paths.push(path);
            }
            app.dropped_file_count = paths.len().min(20);
            paths.truncate(20);
            app.drop_gesture_done = true;
            Task::done(Msg::DropFiles(paths))
        }
        window::Event::FilesHoveredLeft => {
            app.dropped_file_count = 0;
            app.dropped_hover_paths.clear();
            app.drop_gesture_done = false;
            Task::none()
        }
        _ => Task::none(),
    }
}

/// Stops the Missions engine before the app exits.
pub(super) fn quit(app: &mut App) -> Task<Msg> {
    let store = app.local_history.clone();
    let mut records = app.local_history_queue.clone();
    if let Some(current) = app.local_history_current.clone() {
        records.push_front(current);
    }
    Task::perform(
        async move {
            std::thread::spawn(move || {
                for record in records {
                    store.record(
                        &record.0,
                        &record.1,
                        &record.2,
                        dawsha_files::RecordOptions {
                            source: dawsha_files::HistorySource::You,
                            by: None,
                            label: Some("Saved".to_string()),
                            at: None,
                        },
                    );
                }
                store.flush()
            })
            .join()
            .map_err(|_| "Local History could not finish saving.".to_string())?
        },
        Msg::QuitHistoryFlushed,
    )
}

pub(super) fn quit_finished(app: &mut App, result: Result<(), String>) -> Task<Msg> {
    if let Err(error) = result {
        app.status = format!("Local History could not be saved: {error}");
    }
    app.services.runtime.stop_container_log();
    close_engine(app);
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
